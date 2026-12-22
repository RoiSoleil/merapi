package org.merapi.bridge;

import java.io.IOException;
import java.io.InputStream;
import java.lang.ref.SoftReference;
import java.lang.reflect.Field;
import java.net.URI;
import java.net.URL;
import java.net.URLClassLoader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.security.CodeSource;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Enumeration;
import java.util.HexFormat;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.LinkedList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Properties;
import java.util.TimeZone;
import java.util.TreeMap;
import java.util.jar.Attributes;
import java.util.jar.JarEntry;
import java.util.jar.JarFile;
import java.util.jar.Manifest;
import java.util.zip.ZipFile;

final class ProcessorLoaders {
    enum Mode { OFF, VERIFIED, ALL }

    private record Archives(URL[] urls, List<JarFile> jars, URLClassLoader resources) {
        void close() {
            for (JarFile jar : jars) {
                try {
                    jar.close();
                } catch (IOException e) {
                }
            }
        }
    }

    static final class Shared extends URLClassLoader {
        private volatile Archives archives;
        private volatile boolean incomplete;

        Shared(URL[] urls, ClassLoader parent) {
            super(urls, parent);
        }

        boolean open(List<Path> paths) {
            URL[] urls = getURLs();
            Archives opened = new Archives(urls, new ArrayList<>(), new URLClassLoader(urls, null));
            try {
                for (Path path : paths) {
                    opened.jars().add(new JarFile(path.toFile(), true, ZipFile.OPEN_READ,
                            JarFile.runtimeVersion()));
                }
            } catch (IOException | RuntimeException e) {
                opened.close();
                return false;
            }
            archives = opened;
            return true;
        }

        void suspend() {
            Archives opened = archives;
            archives = null;
            opened.close();
            synchronized (CLOSING) {
                CLOSING.add(opened.resources());
            }
        }

        @Override
        public void close() {
        }

        @Override
        protected Class<?> findClass(String name) throws ClassNotFoundException {
            Archives opened = archives;
            if (opened == null) {
                incomplete = true;
            }
            String path = name.replace('.', '/').concat(".class");
            for (int i = 0; opened != null && i < opened.jars().size(); i++) {
                JarFile jar = opened.jars().get(i);
                JarEntry entry;
                byte[] bytes;
                Manifest manifest;
                try {
                    entry = jar.getJarEntry(path);
                    if (entry == null) {
                        continue;
                    }
                    try (InputStream in = jar.getInputStream(entry)) {
                        bytes = in.readAllBytes();
                    }
                    manifest = jar.getManifest();
                } catch (IOException | IllegalStateException e) {
                    incomplete = true;
                    throw new ClassNotFoundException(name, e);
                }
                URL url = opened.urls()[i];
                define(name, manifest, url);
                return defineClass(name, bytes, 0, bytes.length, new CodeSource(url, entry.getCodeSigners()));
            }
            throw new ClassNotFoundException(name);
        }

        private void define(String name, Manifest manifest, URL url) {
            int dot = name.lastIndexOf('.');
            if (dot >= 0 && getDefinedPackage(name.substring(0, dot)) == null) {
                definePackage(name.substring(0, dot), manifest == null ? new Manifest() : manifest, url);
            }
        }

        @Override
        public URL findResource(String name) {
            Archives opened = archives;
            return opened == null ? null : opened.resources().findResource(name);
        }

        @Override
        public Enumeration<URL> findResources(String name) throws IOException {
            Archives opened = archives;
            return opened == null ? Collections.emptyEnumeration() : opened.resources().findResources(name);
        }

        @Override
        public InputStream getResourceAsStream(String name) {
            InputStream inherited = getParent().getResourceAsStream(name);
            Archives opened = archives;
            return inherited != null || opened == null ? inherited : opened.resources().getResourceAsStream(name);
        }

        Class<?> loaded(String name) {
            return findLoadedClass(name);
        }
    }

    record Lease(Key key, Shared loader) {}

    private record Key(List<Path> paths, List<Object> stamps, Map<String, String> properties,
            List<Object> defaults) {}

    private record Idle(Key key, SoftReference<Shared> loader) {}

    private record Archive(Object stamp, Mode mode) {}

    private static final String PROPERTY = "merapi.processor-loaders";
    private static final String SERVICES = "META-INF/services/";
    private static final int MAX_IDLE = 8;
    private static final int MAX_ARCHIVES = 1024;
    private static final LinkedList<Idle> IDLE = new LinkedList<>();
    private static final List<URLClassLoader> CLOSING = new ArrayList<>();
    private static final LinkedHashMap<Path, Archive> ARCHIVES = new LinkedHashMap<>(16, 0.75f, true);

    private static final Map<String, String> VERIFIED = Map.ofEntries(
            Map.entry("lombok 1.18.30", "c06d1f7f519c7ba0131d0a9aa7de9b70"),
            Map.entry("lombok 1.18.32", "ebbe01719985b775f5ef572866a2c4b7"),
            Map.entry("lombok 1.18.34", "1c31a1a422c653d9a3028edc089b5c81"),
            Map.entry("lombok 1.18.36", "44ebf1b9aca07797cd96b82fe80d2569"),
            Map.entry("lombok 1.18.38", "a4cb98ded37b32015327104154579708"),
            Map.entry("lombok 1.18.40", "f864e607ce7a7ced3dd1bd3310ed32e5"),
            Map.entry("lombok 1.18.42", "f05f72747b000dba6127140582a71417"),
            Map.entry("lombok 1.18.44", "e40edff39c008d08d65556d2192cc026"),
            Map.entry("lombok 1.18.46", "7932f613d90f4088ee573c59992cbf83"),
            Map.entry("lombok 1.18.48", "733f6de4f8e6c376e453a725223ba6d4"),
            Map.entry("lombok-mapstruct-binding 0.2.0", "5763ac5c9db7410619b1121192fcc06b"),
            Map.entry("mapstruct-processor 1.4.2.Final", "fed2197aef092a6d8c287e5b1d2fbdda"),
            Map.entry("mapstruct-processor 1.5.0.Final", "891648f44a0b78c976262ff5d52e5d2e"),
            Map.entry("mapstruct-processor 1.5.2.Final", "26bda46da91beb7d4d808916444d4301"),
            Map.entry("mapstruct-processor 1.5.3.Final", "134fbd5b7078740f68581632db4b9440"),
            Map.entry("mapstruct-processor 1.5.5.Final", "5017eed1cf0842635f985975464004e6"),
            Map.entry("mapstruct-processor 1.6.0", "fff2d2ed636b9237e0b525d0a9f7092a"),
            Map.entry("mapstruct-processor 1.6.2", "92d5e84013f8ff80b9ac9919a228c932"),
            Map.entry("mapstruct-processor 1.6.3", "2b1a4681d734f08326efd50c6e086de4"),
            Map.entry("mapstruct-processor 1.7.0.Beta2", "5a8ffd0d76b60826cff363740937a937"),
            Map.entry("spring-boot-configuration-processor 2.3.2.RELEASE",
                    "eadef356c661409aaf76e8af5144d5df"),
            Map.entry("spring-boot-configuration-processor 2.7.18",
                    "2d7d2cade0403e0e88c81d2aaf236c59"),
            Map.entry("spring-boot-configuration-processor 3.4.5",
                    "0a4f4fb09ef7484ead7f572f0a216759"),
            Map.entry("spring-boot-configuration-processor 3.5.0",
                    "4a12f01e833b60a3d6f863aca06f49b9"),
            Map.entry("spring-boot-configuration-processor 3.5.15",
                    "e3833fd040ff5835778988956ec113d7"),
            Map.entry("spring-boot-configuration-processor 4.0.2",
                    "f8543f377259016fbcd47c51e8735426"),
            Map.entry("spring-boot-configuration-processor 4.1.1",
                    "97d84613338e9a8c5376974a9210f612"),
            Map.entry("spring-boot-configuration-processor 4.1.2",
                    "e28e3446c6a62ed1e337431616eb5f33"));

    private static int running;

    private ProcessorLoaders() {
    }

    static Mode mode(boolean attached) {
        String value = System.getProperty(PROPERTY);
        if (value == null) {
            return attached ? Mode.VERIFIED : Mode.OFF;
        }
        return switch (value) {
            case "verified" -> Mode.VERIFIED;
            case "all" -> Mode.ALL;
            default -> Mode.OFF;
        };
    }

    static void enter() {
        synchronized (CLOSING) {
            running++;
        }
    }

    static void leave() {
        synchronized (CLOSING) {
            if (--running == 0) {
                for (URLClassLoader resources : CLOSING) {
                    try {
                        resources.close();
                    } catch (IOException e) {
                    }
                }
                CLOSING.clear();
            }
        }
    }

    static Lease acquire(URL[] urls, ClassLoader parent, Mode mode) {
        if (mode == Mode.OFF || urls.length == 0) {
            return null;
        }
        Key key = key(urls);
        if (key == null || !accepted(key, mode)) {
            return null;
        }
        Shared found = null;
        synchronized (IDLE) {
            for (Iterator<Idle> iterator = IDLE.iterator(); found == null && iterator.hasNext();) {
                Idle idle = iterator.next();
                Shared loader = idle.loader().get();
                if (loader == null) {
                    iterator.remove();
                } else if (idle.key().paths().equals(key.paths())) {
                    iterator.remove();
                    if (idle.key().equals(key)) {
                        found = loader;
                    }
                }
            }
        }
        if (found != null && found.open(key.paths())) {
            if (!found.incomplete && key.equals(refreshed(key))) {
                return new Lease(key, found);
            }
            found.suspend();
        }
        Shared loader = new Shared(urls, parent);
        return loader.open(key.paths()) ? new Lease(key, loader) : null;
    }

    static void release(Lease lease, boolean reusable) {
        Shared loader = lease.loader();
        boolean kept;
        try {
            kept = reusable && !loader.incomplete && lease.key().equals(refreshed(lease.key())) && reset(loader);
        } finally {
            loader.suspend();
        }
        if (!kept) {
            return;
        }
        synchronized (IDLE) {
            IDLE.addFirst(new Idle(lease.key(), new SoftReference<>(loader)));
            if (IDLE.size() > MAX_IDLE) {
                IDLE.removeLast();
            }
        }
    }

    private static Key key(URL[] urls) {
        List<Path> paths = new ArrayList<>(urls.length);
        for (URL url : urls) {
            try {
                paths.add(Path.of(URI.create(url.toString())));
            } catch (RuntimeException e) {
                return null;
            }
        }
        return key(paths);
    }

    private static Key refreshed(Key key) {
        return key(key.paths());
    }

    private static Key key(List<Path> paths) {
        List<Object> stamps = new ArrayList<>(paths.size());
        for (Path path : paths) {
            Object stamp = CachingJavacFileManager.SharedFSInfo.stamp(path);
            if (stamp == null) {
                return null;
            }
            stamps.add(stamp);
        }
        Map<String, String> properties = new TreeMap<>();
        Properties system = System.getProperties();
        for (String name : system.stringPropertyNames()) {
            if (name.startsWith("lombok.") || name.startsWith("shadow.")) {
                properties.put(name, system.getProperty(name, ""));
            }
        }
        return new Key(paths, stamps, properties, List.of(Locale.getDefault(),
                Locale.getDefault(Locale.Category.DISPLAY), Locale.getDefault(Locale.Category.FORMAT),
                TimeZone.getDefault()));
    }

    private static boolean accepted(Key key, Mode mode) {
        for (int i = 0; i < key.paths().size(); i++) {
            Path path = key.paths().get(i);
            Object stamp = key.stamps().get(i);
            Archive known;
            synchronized (ARCHIVES) {
                known = ARCHIVES.get(path);
            }
            if (known == null || !known.stamp().equals(stamp)) {
                known = new Archive(stamp, inspect(path));
                synchronized (ARCHIVES) {
                    ARCHIVES.put(path, known);
                    if (ARCHIVES.size() > MAX_ARCHIVES) {
                        ARCHIVES.remove(ARCHIVES.keySet().iterator().next());
                    }
                }
            }
            if (known.mode() == Mode.OFF || mode == Mode.VERIFIED && known.mode() != Mode.VERIFIED) {
                return false;
            }
        }
        return true;
    }

    private static Mode inspect(Path path) {
        try (JarFile jar = new JarFile(path.toFile(), false)) {
            Manifest manifest = jar.getManifest();
            if (manifest != null && (manifest.getMainAttributes().containsKey(Attributes.Name.CLASS_PATH)
                    || manifest.getMainAttributes().containsKey(Attributes.Name.SEALED)
                    || manifest.getEntries().values().stream()
                            .anyMatch(entry -> entry.containsKey(Attributes.Name.SEALED)))) {
                return Mode.OFF;
            }
            boolean services = false;
            StringBuilder content = new StringBuilder();
            for (JarEntry entry : Collections.list(jar.entries())) {
                if (!entry.isDirectory()) {
                    services |= entry.getName().startsWith(SERVICES);
                    content.append(entry.getName()).append(' ').append(entry.getCrc()).append(' ')
                            .append(entry.getSize()).append('\n');
                }
            }
            return !services || VERIFIED.containsValue(HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256")
                    .digest(content.toString().getBytes(StandardCharsets.UTF_8)), 0, 16))
                            ? Mode.VERIFIED : Mode.ALL;
        } catch (IOException | GeneralSecurityException | RuntimeException e) {
            return Mode.OFF;
        }
    }

    private static boolean reset(Shared loader) {
        try {
            Class<?> notifier = loader.loaded("lombok.launch.AnnotationProcessorHider$AstModificationNotifierData");
            if (notifier != null) {
                field(notifier, "lombokInvoked").setBoolean(null, false);
            }
            Class<?> launcher = loader.loaded("lombok.launch.Main");
            ClassLoader shadow = launcher == null ? null : (ClassLoader) field(launcher, "classLoader").get(null);
            if (shadow != null && System.getProperty("lombok.disableConfig") == null) {
                Class<?> configuration = Class.forName("lombok.core.LombokConfiguration", true, shadow);
                Field cache = field(configuration, "cache");
                cache.set(null, cache.getType().getConstructor().newInstance());
                for (var method : configuration.getMethods()) {
                    if (method.getName().equals("overrideConfigurationResolverFactory")) {
                        method.invoke(null, (Object) null);
                        return true;
                    }
                }
                return false;
            }
            return true;
        } catch (ReflectiveOperationException | LinkageError | RuntimeException e) {
            return false;
        }
    }

    private static Field field(Class<?> type, String name) throws NoSuchFieldException {
        Field field = type.getDeclaredField(name);
        field.setAccessible(true);
        return field;
    }
}
