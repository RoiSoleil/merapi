package org.merapi.api;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.net.JarURLConnection;
import java.net.URISyntaxException;
import java.net.URL;
import java.net.URLConnection;
import java.nio.charset.StandardCharsets;
import java.nio.file.DirectoryStream;
import java.nio.file.FileAlreadyExistsException;
import java.nio.file.FileSystems;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.nio.file.attribute.FileTime;
import java.nio.file.attribute.PosixFileAttributes;
import java.nio.file.attribute.PosixFilePermission;
import java.nio.file.attribute.PosixFilePermissions;
import java.nio.file.attribute.UserPrincipal;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.time.Duration;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HexFormat;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.concurrent.TimeUnit;
import java.util.jar.JarEntry;
import java.util.jar.JarFile;

final class MerapiNative {
    private static final String NAME = System.mapLibraryName("merapi_jni");
    private static final String STAMP = ".stamp";
    private static final String COPIES = "-copies";
    private static final int MAX_COPIES = 64;
    private static final Duration STALE = Duration.ofDays(30);
    private static boolean loaded;
    private static Throwable failure;
    private static UserPrincipal user;
    private static Path extractedLibrary;
    private static boolean explicit;

    private MerapiNative() {
    }

    static native Object[] compile(String[] args, String javaHome, boolean listener, boolean attach,
            boolean task);

    static native String checkOptions(String[] args);

    private interface Bytes {
        byte[] read() throws IOException;
    }

    private static Path besideJar() {
        try {
            Path jar = Path.of(MerapiNative.class.getProtectionDomain().getCodeSource().getLocation().toURI());
            return jar.getParent() == null ? null : jar.getParent().resolve(NAME);
        } catch (URISyntaxException | RuntimeException e) {
            return null;
        }
    }

    static String platform() {
        String os = System.getProperty("os.name", "").toLowerCase(Locale.ROOT);
        String arch = System.getProperty("os.arch", "").toLowerCase(Locale.ROOT);
        String system = os.startsWith("windows") ? "windows" : os.startsWith("mac") ? "macos" : os.replace(' ', '-');
        String machine = switch (arch) {
            case "amd64", "x86_64" -> "x86_64";
            case "aarch64", "arm64" -> "aarch64";
            default -> arch;
        };
        return system + "-" + machine;
    }

    private static String env(String name) {
        String value = System.getenv(name);
        return value == null || value.isEmpty() ? null : value;
    }

    private static boolean debugNative() {
        String value = env("MERAPI_NATIVE_DEBUG");
        return value != null && !"0".equals(value);
    }

    private static void debugLog(String message) {
        if (debugNative()) {
            System.err.println("merapi-native-debug: " + message);
            System.err.flush();
        }
    }

    private static String describe(Throwable e) {
        String text = e.getClass().getName() + ": " + e.getMessage();
        for (Throwable suppressed : e.getSuppressed()) {
            text += " [suppressed: " + suppressed.getClass().getName() + ": " + suppressed.getMessage() + "]";
        }
        return text;
    }

    private static Path platformCache() {
        String configured = env("MERAPI_CACHE_DIR");
        if (configured != null) {
            return Path.of(configured);
        }
        String os = System.getProperty("os.name", "").toLowerCase(Locale.ROOT);
        String home = env("HOME");
        if (os.startsWith("windows")) {
            String local = env("LOCALAPPDATA");
            return local == null ? null : Path.of(local, "merapi");
        }
        if (os.startsWith("mac")) {
            return home == null ? null : Path.of(home, "Library", "Caches", "merapi");
        }
        String xdg = env("XDG_CACHE_HOME");
        if (xdg != null) {
            return Path.of(xdg, "merapi");
        }
        return home == null ? null : Path.of(home, ".cache", "merapi");
    }

    private static Path temporaryCache() {
        return Path.of(System.getProperty("java.io.tmpdir"), "merapi-" + System.getProperty("user.name", "user"));
    }

    private static boolean posix() {
        return FileSystems.getDefault().supportedFileAttributeViews().contains("posix");
    }

    private static UserPrincipal currentUser(Path where) throws IOException {
        if (user == null) {
            try {
                user = FileSystems.getDefault().getUserPrincipalLookupService()
                        .lookupPrincipalByName(System.getProperty("user.name"));
            } catch (IOException | RuntimeException e) {
                Path probe = Files.createTempFile(where, "merapi", ".owner");
                try {
                    user = Files.getOwner(probe, LinkOption.NOFOLLOW_LINKS);
                } finally {
                    Files.deleteIfExists(probe);
                }
            }
        }
        return user;
    }

    private static void sharedRoot(Path root) throws IOException {
        if (!posix()) {
            return;
        }
        int mode = (Integer) Files.getAttribute(root, "unix:mode");
        boolean othersWrite = (mode & 0002) != 0;
        boolean sticky = (mode & 01000) != 0;
        if (othersWrite && !(sticky && Files.getOwner(root).equals(currentUser(root)))) {
            throw new IOException(root + " is writable by other users");
        }
    }

    private static Path privateDirectory(Path dir) throws IOException {
        if (!posix()) {
            Files.createDirectories(dir);
            return dir;
        }
        if (!Files.isDirectory(dir, LinkOption.NOFOLLOW_LINKS)) {
            try {
                Files.createDirectory(dir,
                        PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rwx------")));
            } catch (FileAlreadyExistsException e) {
                if (!Files.isDirectory(dir, LinkOption.NOFOLLOW_LINKS)) {
                    throw e;
                }
            }
        }
        PosixFileAttributes attributes = Files.readAttributes(dir, PosixFileAttributes.class,
                LinkOption.NOFOLLOW_LINKS);
        Set<PosixFilePermission> permissions = attributes.permissions();
        if (!attributes.owner().equals(currentUser(dir))
                || permissions.contains(PosixFilePermission.GROUP_WRITE)
                || permissions.contains(PosixFilePermission.OTHERS_WRITE)) {
            throw new IOException(dir + " is not private to " + currentUser(dir).getName());
        }
        return dir;
    }

    private static Path libraries(Path root, boolean shared) throws IOException {
        Path real;
        if (shared) {
            Path parent = root.toAbsolutePath().getParent();
            if (parent != null) {
                Files.createDirectories(parent);
            }
            real = privateDirectory(root);
        } else {
            Files.createDirectories(root);
            real = root.toRealPath();
            sharedRoot(real);
        }
        return privateDirectory(real.resolve("jni"));
    }

    private static List<Path> roots() {
        List<Path> roots = new ArrayList<>();
        Path cache = platformCache();
        if (cache != null) {
            roots.add(cache);
        }
        roots.add(temporaryCache());
        return roots;
    }

    private static Path firstLibraries(List<IOException> problems) {
        for (Path root : roots()) {
            try {
                return libraries(root, root.equals(temporaryCache()));
            } catch (IOException | RuntimeException e) {
                problems.add(e instanceof IOException io ? io : new IOException(e));
            }
        }
        return null;
    }

    private static String stamp(Path file) throws IOException {
        return Files.size(file) + ":" + Files.getLastModifiedTime(file, LinkOption.NOFOLLOW_LINKS).toMillis();
    }

    private static boolean stamped(Path target) {
        try {
            Path mark = target.resolveSibling(NAME + STAMP);
            return Files.isRegularFile(target, LinkOption.NOFOLLOW_LINKS)
                    && Files.isRegularFile(mark, LinkOption.NOFOLLOW_LINKS)
                    && Files.readString(mark, StandardCharsets.UTF_8).equals(stamp(target));
        } catch (IOException e) {
            return false;
        }
    }

    private static void touch(Path dir) {
        try {
            Files.setLastModifiedTime(dir, FileTime.from(Instant.now()));
        } catch (IOException | RuntimeException e) {
            return;
        }
    }

    private static Path place(Path dir, Bytes source) throws IOException {
        privateDirectory(dir);
        touch(dir);
        Path target = dir.resolve(NAME);
        Path mark = dir.resolve(NAME + STAMP);
        if (stamped(target)) {
            return target;
        }
        byte[] bytes = source.read();
        Path draft = Files.createTempFile(dir, NAME, ".tmp");
        try {
            Files.write(draft, bytes);
            Files.move(draft, target, StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
        } catch (IOException e) {
            Files.deleteIfExists(draft);
            if (!Files.isRegularFile(target, LinkOption.NOFOLLOW_LINKS)
                    || !Arrays.equals(Files.readAllBytes(target), bytes)) {
                throw e;
            }
        }
        Files.writeString(mark, stamp(target), StandardCharsets.UTF_8);
        touch(dir);
        return target;
    }

    private static void removeStale(Path libraries, String current) {
        Instant now = Instant.now();
        try (DirectoryStream<Path> entries = Files.newDirectoryStream(libraries)) {
            for (Path entry : entries) {
                String name = entry.getFileName().toString();
                if (name.equals(current) || name.equals(current + COPIES)) {
                    continue;
                }
                FileTime used = Files.getLastModifiedTime(entry, LinkOption.NOFOLLOW_LINKS);
                if (used.toInstant().plus(STALE).isBefore(now)) {
                    delete(entry);
                }
            }
        } catch (IOException | RuntimeException e) {
            return;
        }
    }

    private static void delete(Path path) {
        try {
            if (Files.isDirectory(path, LinkOption.NOFOLLOW_LINKS)) {
                try (DirectoryStream<Path> entries = Files.newDirectoryStream(path)) {
                    for (Path entry : entries) {
                        delete(entry);
                    }
                }
            }
            Files.deleteIfExists(path);
        } catch (IOException | RuntimeException e) {
            return;
        }
    }

    private static String digest(byte[] bytes) {
        try {
            return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(bytes)).substring(0, 32);
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    private static byte[] readResource(URL url) throws IOException {
        URLConnection connection = url.openConnection();
        connection.setUseCaches(false);
        try (InputStream in = connection.getInputStream()) {
            return in.readAllBytes();
        }
    }

    private static String resourceKey(URL url) throws IOException {
        URLConnection connection = url.openConnection();
        if (connection instanceof JarURLConnection jar) {
            jar.setUseCaches(false);
            try (JarFile file = jar.getJarFile()) {
                JarEntry entry = file.getJarEntry(jar.getEntryName());
                if (entry != null && entry.getCrc() != -1 && entry.getSize() != -1) {
                    return String.format("%08x-%d", entry.getCrc(), entry.getSize());
                }
            }
        }
        return digest(readResource(url));
    }

    private static Path extracted() throws IOException {
        URL url = MerapiNative.class.getResource("native/" + platform() + "/" + NAME);
        if (url == null) {
            return null;
        }
        String key = resourceKey(url);
        List<IOException> problems = new ArrayList<>();
        for (Path root : roots()) {
            try {
                Path libraries = libraries(root, root.equals(temporaryCache()));
                removeStale(libraries, key);
                return place(libraries.resolve(key), () -> readResource(url));
            } catch (IOException | RuntimeException e) {
                problems.add(e instanceof IOException io ? io : new IOException(e));
            }
        }
        IOException failed = new IOException("cannot extract Merapi's native library into " + roots());
        problems.forEach(failed::addSuppressed);
        throw failed;
    }

    private static boolean sharedWithAnotherLoader(UnsatisfiedLinkError e) {
        String message = e.getMessage();
        return message != null && message.contains("already loaded in another classloader");
    }

    private static void loadFile(Path file) {
        String path = file.toAbsolutePath().toString();
        debugLog("System.load path=" + path + " loader=" + MerapiNative.class.getClassLoader());
        try {
            System.load(path);
            debugLog("System.load ok path=" + path);
        } catch (UnsatisfiedLinkError shared) {
            debugLog("System.load failed path=" + path + " error=" + describe(shared));
            if (!sharedWithAnotherLoader(shared)) {
                throw shared;
            }
            try {
                loadCopy(file, shared);
            } catch (IOException e) {
                shared.addSuppressed(e);
                throw shared;
            }
        }
    }

    private static String machId(String key, int index) {
        StringBuilder id = new StringBuilder("@rpath/mc");
        int kept = 0;
        for (int i = 0; i < key.length() && kept < 8; i++) {
            char c = key.charAt(i);
            if (Character.isLetterOrDigit(c)) {
                id.append(c);
                kept++;
            }
        }
        return id.append('-').append(index).append(".dylib").toString();
    }

    private static boolean runTool(Path target, String... command) {
        List<String> args = new ArrayList<>(List.of(command));
        args.add(target.toString());
        Process process;
        try {
            process = new ProcessBuilder(args).redirectErrorStream(true).start();
        } catch (IOException e) {
            debugLog("tool start failed command=" + args + " error=" + describe(e));
            return false;
        }
        try {
            if (!process.waitFor(60, TimeUnit.SECONDS)) {
                process.destroyForcibly();
                debugLog("tool timeout command=" + args);
                return false;
            }
            String output = new String(process.getInputStream().readAllBytes(), StandardCharsets.UTF_8).strip();
            int exit = process.exitValue();
            if (output.length() > 2000) {
                output = output.substring(0, 2000) + "...";
            }
            debugLog("tool command=" + args + " exit=" + exit + " output=" + output);
            return exit == 0;
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            process.destroyForcibly();
            debugLog("tool interrupted command=" + args);
            return false;
        } catch (IOException e) {
            debugLog("tool read failed command=" + args + " error=" + describe(e));
            return false;
        }
    }

    private static boolean rewriteMachId(Path copy, String key, int index) {
        String id = machId(key, index);
        debugLog("rewriteMachId start copy=" + copy.toAbsolutePath() + " id=" + id);
        Path draft = null;
        try {
            draft = Files.createTempFile(copy.getParent(), "machid-", ".dylib");
            Files.copy(copy, draft, StandardCopyOption.REPLACE_EXISTING);
            boolean installed = runTool(draft, "/usr/bin/install_name_tool", "-id", id);
            boolean signed = installed && runTool(draft, "/usr/bin/codesign", "-f", "-s", "-");
            debugLog("rewriteMachId tools copy=" + copy.toAbsolutePath() + " id=" + id
                    + " install_name_tool=" + installed + " codesign=" + signed);
            if (!installed || !signed) {
                return false;
            }
            try {
                Files.move(draft, copy, StandardCopyOption.ATOMIC_MOVE,
                        StandardCopyOption.REPLACE_EXISTING);
            } catch (IOException e) {
                Files.move(draft, copy, StandardCopyOption.REPLACE_EXISTING);
            }
            draft = null;
            try {
                Files.writeString(copy.resolveSibling(NAME + STAMP), stamp(copy), StandardCharsets.UTF_8);
            } catch (IOException ignored) {
            }
            debugLog("rewriteMachId ok copy=" + copy.toAbsolutePath() + " id=" + id);
            return true;
        } catch (IOException | RuntimeException e) {
            debugLog("rewriteMachId failed copy=" + copy.toAbsolutePath() + " id=" + id + " error=" + describe(e));
            return false;
        } finally {
            if (draft != null) {
                try {
                    Files.deleteIfExists(draft);
                } catch (IOException ignored) {
                }
            }
        }
    }

    private static void restorePlainCopy(Path copy, Path file) throws IOException {
        Files.deleteIfExists(copy.resolveSibling(NAME + STAMP));
        place(copy.getParent(), () -> Files.readAllBytes(file));
    }

    private static void loadCopy(Path file, UnsatisfiedLinkError shared) throws IOException {
        Path parent = file.toAbsolutePath().getParent();
        String key = file.equals(extractedLibrary) && parent != null
                ? parent.getFileName().toString()
                : "lib-" + digest(Files.readAllBytes(file));
        List<IOException> problems = new ArrayList<>();
        Path libraries = firstLibraries(problems);
        if (libraries == null) {
            problems.forEach(shared::addSuppressed);
            throw shared;
        }
        Path copies = privateDirectory(libraries.resolve(key + COPIES));
        touch(copies);
        debugLog("loadCopy start file=" + file.toAbsolutePath() + " key=" + key + " copies=" + copies
                + " platform=" + platform());
        for (int index = 1; index <= MAX_COPIES; index++) {
            Path copy = place(copies.resolve(Integer.toString(index)), () -> Files.readAllBytes(file));
            boolean patched = platform().startsWith("macos") && rewriteMachId(copy, key, index);
            String copyPath = copy.toAbsolutePath().toString();
            debugLog("loadCopy attempt index=" + index + " copy=" + copyPath + " patched=" + patched);
            try {
                System.load(copyPath);
                debugLog("loadCopy ok index=" + index + " copy=" + copyPath + " patched=" + patched);
                return;
            } catch (UnsatisfiedLinkError e) {
                debugLog("loadCopy failed index=" + index + " copy=" + copyPath + " patched=" + patched
                        + " error=" + describe(e));
                if (patched && !sharedWithAnotherLoader(e)) {
                    shared.addSuppressed(e);
                    debugLog("loadCopy restoring plain copy index=" + index + " copy=" + copyPath);
                    restorePlainCopy(copy, file);
                    try {
                        System.load(copyPath);
                        debugLog("loadCopy plain ok index=" + index + " copy=" + copyPath);
                        return;
                    } catch (UnsatisfiedLinkError plain) {
                        debugLog("loadCopy plain failed index=" + index + " copy=" + copyPath
                                + " error=" + describe(plain));
                        if (!sharedWithAnotherLoader(plain)) {
                            shared.addSuppressed(plain);
                            throw shared;
                        }
                        continue;
                    }
                }
                if (!sharedWithAnotherLoader(e)) {
                    shared.addSuppressed(e);
                    throw shared;
                }
            }
        }
        UnsatisfiedLinkError exhausted = new UnsatisfiedLinkError("Merapi's native library is already loaded by "
                + MAX_COPIES + " other class loaders of this JVM (copies in " + copies + ")");
        exhausted.initCause(shared);
        throw exhausted;
    }

    private static void loadOnce() {
        String library = System.getProperty("merapi.library");
        if (library == null) {
            library = System.getenv("MERAPI_LIBRARY");
        }
        if (library != null) {
            explicit = true;
            File file = new File(library);
            if (file.isDirectory()) {
                file = new File(file, NAME);
            }
            loadFile(file.toPath());
            return;
        }
        Path beside = besideJar();
        if (beside != null && Files.isRegularFile(beside)) {
            loadFile(beside);
            return;
        }
        Path embedded;
        try {
            embedded = extracted();
        } catch (IOException e) {
            UnsatisfiedLinkError failed = new UnsatisfiedLinkError(e.getMessage());
            failed.initCause(e);
            throw failed;
        }
        if (embedded != null) {
            extractedLibrary = embedded;
            try {
                loadFile(embedded);
            } catch (UnsatisfiedLinkError e) {
                if (Files.isRegularFile(embedded)) {
                    throw e;
                }
                try {
                    extractedLibrary = extracted();
                } catch (IOException again) {
                    e.addSuppressed(again);
                    throw e;
                }
                loadFile(extractedLibrary);
            }
            return;
        }
        debugLog("System.loadLibrary merapi_jni loader=" + MerapiNative.class.getClassLoader());
        try {
            System.loadLibrary("merapi_jni");
            debugLog("System.loadLibrary ok merapi_jni");
        } catch (UnsatisfiedLinkError e) {
            debugLog("System.loadLibrary failed merapi_jni error=" + describe(e));
            UnsatisfiedLinkError missing = new UnsatisfiedLinkError("no Merapi native library for "
                    + platform() + ": not in this jar nor next to it, set -Dmerapi.library or MERAPI_LIBRARY");
            missing.initCause(e);
            throw missing;
        }
    }

    static synchronized boolean explicit() {
        return explicit;
    }

    static synchronized void load() {
        if (loaded) {
            return;
        }
        if (failure != null) {
            UnsatisfiedLinkError again = new UnsatisfiedLinkError(failure.getMessage());
            again.initCause(failure);
            throw again;
        }
        try {
            loadOnce();
            checkOptions(new String[0]);
        } catch (LinkageError | RuntimeException e) {
            failure = e;
            throw e;
        }
        loaded = true;
    }
}
