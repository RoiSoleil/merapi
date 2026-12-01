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
import java.util.jar.JarEntry;

final class MerapiNative {
    private static final String NAME = System.mapLibraryName("merapi_jni");
    private static final String STAMP = ".stamp";
    private static final String COPIES = "-copies";
    private static final int MAX_COPIES = 64;
    private static final Duration STALE = Duration.ofDays(30);
    private static boolean loaded;
    private static Throwable failure;
    private static UserPrincipal user;

    private MerapiNative() {
    }

    static native Object[] compile(String[] args, String javaHome, boolean listener, boolean attach);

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

    private static UserPrincipal currentUser() throws IOException {
        if (user == null) {
            user = FileSystems.getDefault().getUserPrincipalLookupService()
                    .lookupPrincipalByName(System.getProperty("user.name"));
        }
        return user;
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
        if (!attributes.owner().equals(currentUser())
                || permissions.contains(PosixFilePermission.GROUP_WRITE)
                || permissions.contains(PosixFilePermission.OTHERS_WRITE)) {
            throw new IOException(dir + " is not private to " + currentUser().getName());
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
        Path target = dir.resolve(NAME);
        Path mark = dir.resolve(NAME + STAMP);
        if (stamped(target)) {
            touch(dir);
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
        try (InputStream in = url.openStream()) {
            return in.readAllBytes();
        }
    }

    private static String resourceKey(URL url) throws IOException {
        URLConnection connection = url.openConnection();
        if (connection instanceof JarURLConnection jar) {
            JarEntry entry = jar.getJarEntry();
            if (entry != null && entry.getCrc() != -1 && entry.getSize() != -1) {
                return String.format("%08x-%d", entry.getCrc(), entry.getSize());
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
        try {
            System.load(file.toAbsolutePath().toString());
        } catch (UnsatisfiedLinkError shared) {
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

    private static void loadCopy(Path file, UnsatisfiedLinkError shared) throws IOException {
        Path parent = file.toAbsolutePath().getParent();
        String key = parent != null && parent.getParent() != null
                && parent.getParent().getFileName() != null
                && parent.getParent().getFileName().toString().equals("jni")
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
        for (int index = 1; index <= MAX_COPIES; index++) {
            Path copy = place(copies.resolve(Integer.toString(index)), () -> Files.readAllBytes(file));
            try {
                System.load(copy.toAbsolutePath().toString());
                return;
            } catch (UnsatisfiedLinkError e) {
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
            loadFile(embedded);
            return;
        }
        try {
            System.loadLibrary("merapi_jni");
        } catch (UnsatisfiedLinkError e) {
            UnsatisfiedLinkError missing = new UnsatisfiedLinkError("no Merapi native library for "
                    + platform() + ": not in this jar nor next to it, set -Dmerapi.library or MERAPI_LIBRARY");
            missing.initCause(e);
            throw missing;
        }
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
        } catch (LinkageError | RuntimeException e) {
            failure = e;
            throw e;
        }
        loaded = true;
    }
}
