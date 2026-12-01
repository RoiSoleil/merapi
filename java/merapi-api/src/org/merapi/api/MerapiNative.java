package org.merapi.api;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.UncheckedIOException;
import java.net.URISyntaxException;
import java.nio.file.DirectoryStream;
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
import java.util.Arrays;
import java.util.HexFormat;
import java.util.Locale;
import java.util.Set;

final class MerapiNative {
    private static final String NAME = System.mapLibraryName("merapi_jni");
    private static final int MAX_COPIES = 64;
    private static final Duration STALE = Duration.ofDays(30);
    private static boolean loaded;

    private MerapiNative() {
    }

    static native Object[] compile(String[] args, String javaHome, boolean listener, boolean attach);

    static native String checkOptions(String[] args);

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

    private static boolean windows() {
        return System.getProperty("os.name", "").toLowerCase(Locale.ROOT).startsWith("windows");
    }

    private static Path cacheRoot() {
        String configured = System.getenv("MERAPI_CACHE_DIR");
        if (configured != null && !configured.isEmpty()) {
            return Path.of(configured);
        }
        String base;
        if (windows()) {
            base = System.getenv("LOCALAPPDATA");
        } else if (System.getProperty("os.name", "").toLowerCase(Locale.ROOT).startsWith("mac")) {
            String home = System.getenv("HOME");
            base = home == null ? null : Path.of(home, "Library", "Caches").toString();
        } else {
            base = System.getenv("XDG_CACHE_HOME");
            if (base == null || base.isEmpty()) {
                String home = System.getenv("HOME");
                base = home == null ? null : Path.of(home, ".cache").toString();
            }
        }
        if (base == null || base.isEmpty()) {
            return Path.of(System.getProperty("java.io.tmpdir"), "merapi-" + System.getProperty("user.name", "user"));
        }
        return Path.of(base, "merapi");
    }

    private static boolean posix() {
        return FileSystems.getDefault().supportedFileAttributeViews().contains("posix");
    }

    private static UserPrincipal user;

    private static UserPrincipal currentUser() throws IOException {
        if (user == null) {
            Path probe = Files.createTempFile("merapi", ".owner");
            try {
                user = Files.getOwner(probe);
            } finally {
                Files.deleteIfExists(probe);
            }
        }
        return user;
    }

    private static Path privateDirectory(Path dir) throws IOException {
        if (posix()) {
            if (!Files.isDirectory(dir, LinkOption.NOFOLLOW_LINKS)) {
                Path parent = dir.toAbsolutePath().getParent();
                if (parent != null) {
                    Files.createDirectories(parent);
                }
                try {
                    Files.createDirectory(dir,
                            PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rwx------")));
                } catch (java.nio.file.FileAlreadyExistsException e) {
                    if (!Files.isDirectory(dir, LinkOption.NOFOLLOW_LINKS)) {
                        throw e;
                    }
                }
            }
            PosixFileAttributes attributes = Files.readAttributes(dir, PosixFileAttributes.class,
                    LinkOption.NOFOLLOW_LINKS);
            Set<PosixFilePermission> permissions = attributes.permissions();
            boolean ownGroup = attributes.group().getName().equals(attributes.owner().getName());
            if (!attributes.owner().equals(currentUser())
                    || (permissions.contains(PosixFilePermission.GROUP_WRITE) && !ownGroup)
                    || permissions.contains(PosixFilePermission.OTHERS_WRITE)) {
                throw new IOException(dir + " is not a private directory of " + System.getProperty("user.name"));
            }
        } else {
            Files.createDirectories(dir);
        }
        return dir;
    }

    private static byte[] sha256(byte[] bytes) {
        try {
            return MessageDigest.getInstance("SHA-256").digest(bytes);
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    private static boolean holds(Path file, byte[] digest) throws IOException {
        return Files.isRegularFile(file, LinkOption.NOFOLLOW_LINKS)
                && Arrays.equals(sha256(Files.readAllBytes(file)), digest);
    }

    private static Path place(Path dir, byte[] bytes, byte[] digest) throws IOException {
        privateDirectory(dir);
        Path target = dir.resolve(NAME);
        if (holds(target, digest)) {
            return target;
        }
        Path draft = Files.createTempFile(dir, NAME, ".tmp");
        try {
            Files.write(draft, bytes);
            Files.move(draft, target, StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
        } catch (IOException e) {
            Files.deleteIfExists(draft);
            if (!holds(target, digest)) {
                throw e;
            }
        }
        if (!holds(target, digest)) {
            throw new IOException(target + " does not hold Merapi's native library");
        }
        return target;
    }

    private static Path libraries() throws IOException {
        return privateDirectory(privateDirectory(cacheRoot()).resolve("jni"));
    }

    private static void removeStale(Path libraries, String current) {
        Instant now = Instant.now();
        try (DirectoryStream<Path> entries = Files.newDirectoryStream(libraries)) {
            for (Path entry : entries) {
                FileTime modified = Files.getLastModifiedTime(entry, LinkOption.NOFOLLOW_LINKS);
                if (!entry.getFileName().toString().equals(current)
                        && modified.toInstant().plus(STALE).isBefore(now)) {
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

    private static Path extracted() throws IOException {
        String resource = "native/" + platform() + "/" + NAME;
        byte[] bytes;
        try (InputStream in = MerapiNative.class.getResourceAsStream(resource)) {
            if (in == null) {
                return null;
            }
            bytes = in.readAllBytes();
        }
        byte[] digest = sha256(bytes);
        String key = HexFormat.of().formatHex(digest);
        Path libraries = libraries();
        removeStale(libraries, key);
        return place(libraries.resolve(key), bytes, digest);
    }

    private static boolean sharedWithAnotherLoader(UnsatisfiedLinkError e) {
        String message = e.getMessage();
        return message != null && message.contains("already loaded in another classloader");
    }

    private static void loadFile(Path file) {
        String path = file.toAbsolutePath().toString();
        try {
            System.load(path);
            return;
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
        byte[] bytes = Files.readAllBytes(file);
        byte[] digest = sha256(bytes);
        Path copies = privateDirectory(libraries().resolve(HexFormat.of().formatHex(digest) + "-copies"));
        for (int index = 1; index <= MAX_COPIES; index++) {
            Path copy = place(copies.resolve(Integer.toString(index)), bytes, digest);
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
        throw shared;
    }

    static synchronized void load() {
        if (loaded) {
            return;
        }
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
        } else {
            Path beside = besideJar();
            Path embedded;
            try {
                embedded = beside != null && Files.isRegularFile(beside) ? beside : extracted();
            } catch (IOException e) {
                throw new UncheckedIOException("cannot extract Merapi's native library", e);
            }
            if (embedded != null) {
                loadFile(embedded);
            } else {
                try {
                    System.loadLibrary("merapi_jni");
                } catch (UnsatisfiedLinkError e) {
                    UnsatisfiedLinkError missing = new UnsatisfiedLinkError("no Merapi native library for "
                            + platform() + ": not in this jar nor next to it, set -Dmerapi.library or MERAPI_LIBRARY");
                    missing.initCause(e);
                    throw missing;
                }
            }
        }
        loaded = true;
    }
}
