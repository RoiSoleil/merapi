package org.merapi.api;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.UncheckedIOException;
import java.net.URISyntaxException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.HexFormat;
import java.util.Locale;

final class MerapiNative {
    private static final String NAME = System.mapLibraryName("merapi_jni");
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

    private static Path cacheRoot() {
        String configured = System.getenv("MERAPI_CACHE_DIR");
        if (configured != null && !configured.isEmpty()) {
            return Path.of(configured);
        }
        return Path.of(System.getProperty("java.io.tmpdir"), "merapi-" + System.getProperty("user.name", "user"));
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
        String digest;
        try {
            digest = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(bytes)).substring(0, 16);
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
        Path dir = cacheRoot().resolve("jni-" + digest);
        Path target = dir.resolve(NAME);
        if (Files.isRegularFile(target) && Files.size(target) == bytes.length) {
            return target;
        }
        Files.createDirectories(dir);
        Path draft = Files.createTempFile(dir, NAME, ".tmp");
        Files.write(draft, bytes);
        try {
            Files.move(draft, target, StandardCopyOption.ATOMIC_MOVE);
        } catch (IOException e) {
            Files.deleteIfExists(draft);
            if (!Files.isRegularFile(target)) {
                throw e;
            }
        }
        return target;
    }

    private static void loadFile(Path file) {
        String path = file.toAbsolutePath().toString();
        try {
            System.load(path);
        } catch (UnsatisfiedLinkError shared) {
            Path copy;
            try {
                copy = Files.createTempFile("merapi_jni-", "-" + NAME);
                Files.copy(file, copy, StandardCopyOption.REPLACE_EXISTING);
            } catch (IOException e) {
                shared.addSuppressed(e);
                throw shared;
            }
            copy.toFile().deleteOnExit();
            try {
                System.load(copy.toAbsolutePath().toString());
            } catch (UnsatisfiedLinkError e) {
                shared.addSuppressed(e);
                throw shared;
            }
        }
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
                System.loadLibrary("merapi_jni");
            }
        }
        loaded = true;
    }
}
