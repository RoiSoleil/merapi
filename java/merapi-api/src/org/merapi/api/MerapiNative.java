package org.merapi.api;

import java.io.File;
import java.net.URISyntaxException;
import java.nio.file.Files;
import java.nio.file.Path;

final class MerapiNative {
    private static boolean loaded;

    private MerapiNative() {
    }

    static native Object[] compile(String[] args, String javaHome, boolean listener);

    static native String checkOptions(String[] args);

    private static Path besideJar() {
        try {
            Path jar = Path.of(MerapiNative.class.getProtectionDomain().getCodeSource().getLocation().toURI());
            return jar.getParent() == null ? null : jar.getParent().resolve(System.mapLibraryName("merapi_jni"));
        } catch (URISyntaxException | RuntimeException e) {
            return null;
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
                file = new File(file, System.mapLibraryName("merapi_jni"));
            }
            System.load(file.getAbsolutePath());
        } else {
            Path beside = besideJar();
            if (beside != null && Files.isRegularFile(beside)) {
                System.load(beside.toAbsolutePath().toString());
            } else {
                System.loadLibrary("merapi_jni");
            }
        }
        loaded = true;
    }
}
