package org.merapi.bridge;

import java.io.IOException;
import java.io.InputStream;
import java.lang.ref.SoftReference;
import java.lang.reflect.Field;
import java.net.URI;
import java.net.URL;
import java.net.URLClassLoader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.CodeSource;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Enumeration;
import java.util.HashSet;
import java.util.HexFormat;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.LinkedList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Properties;
import java.util.Set;
import java.util.TimeZone;
import java.util.TreeMap;
import java.util.concurrent.ConcurrentHashMap;
import java.util.jar.Attributes;
import java.util.jar.JarEntry;
import java.util.jar.JarFile;
import java.util.jar.Manifest;
import java.util.zip.ZipException;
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

    static class Compilation extends URLClassLoader {
        static {
            registerAsParallelCapable();
        }

        private final Mode mode;
        private final Object decision = new Object();
        private boolean decided;
        private boolean released;
        private Lease lease;

        Compilation(URL[] urls, ClassLoader parent, Mode mode) {
            super(urls, parent);
            this.mode = mode;
        }

        @Override
        protected Class<?> findClass(String name) throws ClassNotFoundException {
            if (mode == Mode.OFF || !name.startsWith(LOMBOK)) {
                return super.findClass(name);
            }
            Shared lombok;
            synchronized (decision) {
                if (!decided) {
                    decided = true;
                    lease = lombok(this);
                }
                lombok = lease == null ? null : lease.loader();
                if (lombok != null && released) {
                    Class<?> known = lombok.loaded(name);
                    if (known == null) {
                        throw new ClassNotFoundException(name);
                    }
                    return known;
                }
            }
            if (lombok == null || !lombok.provides(name)) {
                return super.findClass(name);
            }
            if (name.startsWith(LAUNCH) && !name.startsWith(PROCESSORS)) {
                lombok.incomplete = true;
            }
            return lombok.loadClass(name);
        }

        @Override
        public InputStream getResourceAsStream(String name) {
            Lease held;
            synchronized (decision) {
                held = released ? null : lease;
            }
            Archives opened = held == null ? null : held.loader().archives;
            URL url = opened == null ? null : getResource(name);
            if (url == null || !url.toString().startsWith("jar:" + opened.urls()[0] + "!/")) {
                return super.getResourceAsStream(name);
            }
            return opened.resources().getResourceAsStream(name);
        }

        Object stamp(Path path) {
            return CachingJavacFileManager.SharedFSInfo.stamp(path);
        }

        void release(boolean reusable) {
            Lease held;
            synchronized (decision) {
                decided = true;
                held = released ? null : lease;
                released = true;
            }
            if (held != null) {
                ProcessorLoaders.release(held, reusable);
            }
        }
    }

    static final class Shared extends URLClassLoader {
        static {
            registerAsParallelCapable();
        }

        private final Set<String> missed = ConcurrentHashMap.newKeySet();
        private volatile Archives archives;
        private volatile Compilation compilation;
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

        boolean join(Compilation user) {
            for (String name : missed) {
                if (user.findResource(file(name)) != null) {
                    return false;
                }
            }
            compilation = user;
            return true;
        }

        boolean provides(String name) {
            Archives opened = archives;
            if (opened == null) {
                return loaded(name) != null;
            }
            try {
                return opened.jars().stream().anyMatch(jar -> jar.getJarEntry(file(name)) != null);
            } catch (IllegalStateException e) {
                return loaded(name) != null;
            }
        }

        void suspend() {
            Archives opened = archives;
            archives = null;
            compilation = null;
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
            String path = file(name);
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
            Compilation user = compilation;
            if (user == null) {
                throw new ClassNotFoundException(name);
            }
            Class<?> found;
            try {
                found = user.loadClass(name);
            } catch (ClassNotFoundException e) {
                missed.add(name);
                throw e;
            }
            incomplete = true;
            return found;
        }

        private void define(String name, Manifest manifest, URL url) {
            int dot = name.lastIndexOf('.');
            if (dot >= 0 && getDefinedPackage(name.substring(0, dot)) == null) {
                try {
                    definePackage(name.substring(0, dot), manifest == null ? new Manifest() : manifest, url);
                } catch (IllegalArgumentException e) {
                    if (getDefinedPackage(name.substring(0, dot)) == null) {
                        throw e;
                    }
                }
            }
        }

        @Override
        public URL findResource(String name) {
            Compilation user = compilation;
            if (user != null) {
                return user.findResource(name);
            }
            Archives opened = archives;
            return opened == null ? null : opened.resources().findResource(name);
        }

        @Override
        public Enumeration<URL> findResources(String name) throws IOException {
            Compilation user = compilation;
            if (user != null) {
                return user.findResources(name);
            }
            Archives opened = archives;
            return opened == null ? Collections.emptyEnumeration() : opened.resources().findResources(name);
        }

        @Override
        public InputStream getResourceAsStream(String name) {
            Compilation user = compilation;
            if (user != null) {
                return user.getResourceAsStream(name);
            }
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
            List<Object> defaults, boolean lombok) {}

    private record Idle(Key key, SoftReference<Shared> loader) {}

    private record Archive(Object stamp, Mode mode) {}

    private record Contents(Object stamp, Set<String> packages, boolean shadow, boolean processors,
            List<String> classPath) {}

    private static final String PROPERTY = "merapi.processor-loaders";
    private static final String SERVICES = "META-INF/services/";
    private static final String VERSIONS = "META-INF/versions/";
    private static final String LOMBOK = "lombok.";
    private static final String LAUNCH = "lombok.launch.";
    private static final String PROCESSORS = "lombok.launch.AnnotationProcessorHider";
    private static final int MAX_IDLE = 8;
    private static final int MAX_CONTENTS = 4096;
    private static final int MAX_ARCHIVES = 1024;
    private static final LinkedList<Idle> IDLE = new LinkedList<>();
    private static final List<URLClassLoader> CLOSING = new ArrayList<>();
    private static final LinkedHashMap<Path, Archive> ARCHIVES = new LinkedHashMap<>(16, 0.75f, true);
    private static final LinkedHashMap<Path, Contents> CONTENTS = new LinkedHashMap<>(64, 0.75f, true);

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
        List<Path> paths = paths(urls);
        Key key = paths == null ? null : key(paths, false);
        if (key == null || !accepted(key, mode)) {
            return null;
        }
        return lend(key, urls, parent, null);
    }

    private static Lease lombok(Compilation user) {
        URL[] urls = user.getURLs();
        List<Path> paths = paths(urls);
        int index = paths == null ? -1 : lombok(user, paths);
        Key key = index < 0 ? null : key(List.of(paths.get(index)), true);
        if (key == null || !accepted(key, user.mode)) {
            return null;
        }
        return lend(key, new URL[] {urls[index]}, user.getParent(), user);
    }

    private static Lease lend(Key key, URL[] urls, ClassLoader parent, Compilation user) {
        Shared found = null;
        synchronized (IDLE) {
            for (Iterator<Idle> iterator = IDLE.iterator(); found == null && iterator.hasNext();) {
                Idle idle = iterator.next();
                Shared loader = idle.loader().get();
                if (loader == null) {
                    iterator.remove();
                } else if (idle.key().lombok() == key.lombok() && idle.key().paths().equals(key.paths())) {
                    iterator.remove();
                    if (idle.key().equals(key)) {
                        found = loader;
                    }
                }
            }
        }
        if (found != null && found.open(key.paths())) {
            if (!found.incomplete && key.equals(refreshed(key)) && (user == null || found.join(user))) {
                return new Lease(key, found);
            }
            found.suspend();
        }
        Shared loader = new Shared(urls, parent);
        if (!loader.open(key.paths())) {
            return null;
        }
        loader.compilation = user;
        return new Lease(key, loader);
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

    private static List<Path> paths(URL[] urls) {
        List<Path> paths = new ArrayList<>(urls.length);
        for (URL url : urls) {
            try {
                paths.add(Path.of(URI.create(url.toString())));
            } catch (RuntimeException e) {
                return null;
            }
        }
        return paths;
    }

    private static String file(String name) {
        return name.replace('.', '/').concat(".class");
    }

    private static Key refreshed(Key key) {
        return key(key.paths(), key.lombok());
    }

    private static Key key(List<Path> paths, boolean lombok) {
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
                TimeZone.getDefault()), lombok);
    }

    private static int lombok(Compilation user, List<Path> paths) {
        Set<Path> listed = new HashSet<>(paths);
        List<Contents> others = new ArrayList<>();
        Contents lombok = null;
        int index = -1;
        for (int i = 0; i < paths.size(); i++) {
            Path path = paths.get(i);
            Object stamp = user.stamp(path);
            if (stamp == null) {
                if (!Files.notExists(path) && (!Files.isDirectory(path) || occupied(path))) {
                    return -1;
                }
                continue;
            }
            Contents contents = contents(path, stamp);
            if (contents == null || !contained(path, contents.classPath(), listed)) {
                return -1;
            }
            if (contents.packages().contains("lombok/launch")) {
                if (lombok != null || !contents.processors()) {
                    return -1;
                }
                lombok = contents;
                index = i;
            } else if (contents.shadow()) {
                return -1;
            } else if (!contents.packages().isEmpty()) {
                others.add(contents);
            }
        }
        for (Contents other : others) {
            if (lombok == null || !Collections.disjoint(lombok.packages(), other.packages())) {
                return -1;
            }
        }
        return index;
    }

    private static boolean occupied(Path directory) {
        return !Files.notExists(directory.resolve("lombok"))
                || !Files.notExists(directory.resolve("SCL.lombok"))
                || !Files.notExists(directory.resolve("META-INF/ShadowClassLoader"));
    }

    private static boolean contained(Path jar, List<String> classPath, Set<Path> listed) {
        for (String element : classPath) {
            try {
                if (element.indexOf(':') >= 0 || element.indexOf('%') >= 0) {
                    return false;
                }
                Path path = jar.resolveSibling(element).normalize();
                if (!listed.contains(path) && !Files.notExists(path)
                        && (!Files.isDirectory(path) || occupied(path))) {
                    return false;
                }
            } catch (RuntimeException e) {
                return false;
            }
        }
        return true;
    }

    private static Contents contents(Path path, Object stamp) {
        synchronized (CONTENTS) {
            Contents known = CONTENTS.get(path);
            if (known != null && known.stamp().equals(stamp)) {
                return known;
            }
        }
        Contents read = read(path, stamp);
        if (read == null || !stamp.equals(CachingJavacFileManager.SharedFSInfo.stamp(path))) {
            return null;
        }
        synchronized (CONTENTS) {
            CONTENTS.put(path, read);
            if (CONTENTS.size() > MAX_CONTENTS) {
                CONTENTS.remove(CONTENTS.keySet().iterator().next());
            }
        }
        return read;
    }

    private static Contents read(Path path, Object stamp) {
        Set<String> packages = new HashSet<>();
        boolean shadow = false;
        boolean processors = false;
        List<String> classPath = new ArrayList<>();
        try (JarFile jar = new JarFile(path.toFile(), false)) {
            for (Enumeration<JarEntry> entries = jar.entries(); entries.hasMoreElements();) {
                String name = entries.nextElement().getName();
                if (name.startsWith(VERSIONS)) {
                    name = name.substring(name.indexOf('/', VERSIONS.length()) + 1);
                }
                if (name.startsWith("lombok/") && name.endsWith(".class")) {
                    packages.add(name.substring(0, name.lastIndexOf('/')));
                }
                shadow |= name.startsWith("SCL.lombok/") || name.equals("META-INF/ShadowClassLoader");
                processors |= name.equals(SERVICES + "javax.annotation.processing.Processor");
            }
            Manifest manifest = jar.getManifest();
            String value = manifest == null ? null : manifest.getMainAttributes().getValue(Attributes.Name.CLASS_PATH);
            if (value != null) {
                Collections.addAll(classPath, value.trim().split("\\s+"));
            }
        } catch (ZipException e) {
            return new Contents(stamp, Set.of(), false, false, List.of());
        } catch (IOException | RuntimeException e) {
            return null;
        }
        return new Contents(stamp, Set.copyOf(packages), shadow, processors, List.copyOf(classPath));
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
