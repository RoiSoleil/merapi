package org.merapi.bridge;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.net.URI;
import java.net.URISyntaxException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.channels.FileChannel;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.NoSuchFileException;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.nio.file.attribute.BasicFileAttributes;
import java.nio.file.attribute.FileTime;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Enumeration;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.jar.JarEntry;
import java.util.jar.JarFile;
import java.util.jar.Manifest;
import java.util.zip.CRC32;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

final class ClasspathIndex {
    static final class Entry {
        final String qualifiedName;
        final URI uri;
        final long modified;
        private final Path directory;
        private final Path jar;
        private final JarKey key;
        private final String jarEntry;
        private byte[] bytes;

        Entry(String qualifiedName, URI uri, long modified, Path directory) {
            this.qualifiedName = qualifiedName;
            this.uri = uri;
            this.modified = modified;
            this.directory = directory;
            this.jar = null;
            this.key = null;
            this.jarEntry = null;
        }

        Entry(String qualifiedName, URI uri, long modified, Path jar, JarKey key, String jarEntry) {
            this.qualifiedName = qualifiedName;
            this.uri = uri;
            this.modified = modified;
            this.directory = null;
            this.jar = jar;
            this.key = key;
            this.jarEntry = jarEntry;
        }

        synchronized byte[] bytes() throws IOException {
            if (bytes == null) {
                byte[] read = directory != null
                        ? readFile(directory)
                        : readJar(jar, key, jarEntry);
                if (read == null) {
                    throw new IOException("cannot read " + uri);
                }
                bytes = read;
            }
            return bytes;
        }

        InputStream openStream() throws IOException {
            return new ByteArrayInputStream(bytes());
        }
    }

    static final class Lookup {
        final Entry entry;
        final boolean complete;
        final Existence nested;

        Lookup(Entry entry, boolean complete) {
            this(entry, complete, Existence.UNKNOWN);
        }

        Lookup(Entry entry, boolean complete, Existence nested) {
            this.entry = entry;
            this.complete = complete;
            this.nested = nested;
        }
    }

    static final class PackageResult {
        final List<Entry> classes;
        final Entry packageInfo;
        final boolean fallback;

        PackageResult(List<Entry> classes, Entry packageInfo, boolean fallback) {
            this.classes = classes;
            this.packageInfo = packageInfo;
            this.fallback = fallback;
        }

        static PackageResult fallback() {
            return new PackageResult(List.of(), null, true);
        }
    }

    enum Existence {
        ABSENT,
        PRESENT,
        UNKNOWN,
    }

    private record JarKey(Path path, long size, Instant modified, Object fileKey, Object changeKey, int version) {}

    private record ByteKey(JarKey jar, String entry) {}

    private record ZipChangeKey(long offset, long size, long entries, long crc) {}

    static final class Session {
        private final Map<Path, Object> fallbackKeys = new java.util.HashMap<>();

        Object fallbackKey(Path path) {
            if (fallbackKeys.containsKey(path)) {
                return fallbackKeys.get(path);
            }
            Object key = zipChangeKey(path);
            fallbackKeys.put(path, key);
            return key;
        }
    }

    private static final class JarIndex {
        final LinkedHashMap<String, String> classes;
        final Set<String> sources;
        final Map<String, List<String>> packages;
        final Map<String, List<String>> sourcePackages;

        JarIndex(LinkedHashMap<String, String> classes, Set<String> sources,
                Map<String, List<String>> packages, Map<String, List<String>> sourcePackages) {
            this.classes = classes;
            this.sources = sources;
            this.packages = packages;
            this.sourcePackages = sourcePackages;
        }
    }

    private static final class CtSymKey {
        final Path path;
        final long size;
        final Instant modified;
        final Object fileKey;
        final Object changeKey;

        CtSymKey(Path path, long size, Instant modified, Object fileKey, Object changeKey) {
            this.path = path;
            this.size = size;
            this.modified = modified;
            this.fileKey = fileKey;
            this.changeKey = changeKey;
        }

        @Override
        public boolean equals(Object other) {
            if (!(other instanceof CtSymKey key)) {
                return false;
            }
            return path.equals(key.path)
                    && size == key.size
                    && modified.equals(key.modified)
                    && java.util.Objects.equals(fileKey, key.fileKey)
                    && java.util.Objects.equals(changeKey, key.changeKey);
        }

        @Override
        public int hashCode() {
            return java.util.Objects.hash(path, size, modified, fileKey, changeKey);
        }
    }

    private static final int MAX_JARS = 512;
    private static final int MAX_CLASSES = 500_000;
    private static final long MAX_BYTES = 64L * 1024 * 1024;
    private static final int MAX_ENTRY_BYTES = 8 * 1024 * 1024;
    private static final LinkedHashMap<JarKey, JarIndex> JARS =
            new LinkedHashMap<>(64, 0.75f, true);
    private static long jarEntries;
    private static final LinkedHashMap<ByteKey, byte[]> BYTES =
            new LinkedHashMap<>(256, 0.75f, true);
    private static long byteCount;
    private static final class CtSymIndex {
        final Set<String> classes;
        final Set<String> packages;

        CtSymIndex(Set<String> classes, Set<String> packages) {
            this.classes = classes;
            this.packages = packages;
        }
    }

    private static CtSymKey ctSymKey;
    private static CtSymIndex ctSymIndex;
    private static volatile Set<String> bootPackages;
    private static volatile Boolean unixCtime;
    private static final Object LOCK = new Object();

    private ClasspathIndex() {}

    static final class Classpath {
        private final Slot[] slots;
        private final boolean sourcesOnClasspath;

        Classpath(List<Path> paths, List<Path> sources, boolean sourcesOnClasspath) {
            this.sourcesOnClasspath = sourcesOnClasspath;
            this.slots = new Slot[paths.size() + sources.size()];
            boolean cache = paths.size() <= MAX_JARS;
            int index = 0;
            for (Path path : paths) {
                slots[index++] = new Slot(path, cache, false);
            }
            for (Path path : sources) {
                slots[index++] = new Slot(path, false, true);
            }
        }
    }

    private record Archive(Path real, long modified, JarKey key, JarIndex index, boolean checkReal) {}

    private record Attrs(boolean directory, boolean regular, long size, FileTime modified,
            Object fileKey, FileTime ctime) {}

    private static final class FastAttributes {
        private final Method get;
        private final Method directory;
        private final Method regular;
        private final Method size;
        private final Method modified;
        private final Method fileKey;
        private final Method ctime;
        private final Class<?> exceptionType;
        private final Method asIOException;

        private FastAttributes() throws ReflectiveOperationException {
            Class<?> attrs = Class.forName("sun.nio.fs.UnixFileAttributes");
            Class<?> path = Class.forName("sun.nio.fs.UnixPath");
            get = attrs.getDeclaredMethod("get", path, boolean.class);
            get.setAccessible(true);
            directory = attrs.getDeclaredMethod("isDirectory");
            directory.setAccessible(true);
            regular = attrs.getDeclaredMethod("isRegularFile");
            regular.setAccessible(true);
            size = attrs.getDeclaredMethod("size");
            size.setAccessible(true);
            modified = attrs.getDeclaredMethod("lastModifiedTime");
            modified.setAccessible(true);
            fileKey = attrs.getDeclaredMethod("fileKey");
            fileKey.setAccessible(true);
            ctime = attrs.getDeclaredMethod("ctime");
            ctime.setAccessible(true);
            exceptionType = Class.forName("sun.nio.fs.UnixException");
            asIOException = exceptionType.getDeclaredMethod("asIOException", path);
            asIOException.setAccessible(true);
        }

        private static FastAttributes create() {
            try {
                return new FastAttributes();
            } catch (Throwable e) {
                return null;
            }
        }

        Attrs read(Path path) throws IOException, ReflectiveOperationException {
            Object attrs;
            try {
                attrs = get.invoke(null, path, Boolean.TRUE);
            } catch (InvocationTargetException e) {
                Throwable cause = e.getCause();
                if (cause != null && exceptionType.isInstance(cause)) {
                    try {
                        Object translated = asIOException.invoke(cause, path);
                        if (translated instanceof IOException io) {
                            throw io;
                        }
                    } catch (InvocationTargetException inner) {
                        if (inner.getCause() instanceof IOException io) {
                            throw io;
                        }
                    }
                }
                if (cause instanceof IOException io) {
                    throw io;
                }
                if (cause instanceof RuntimeException runtime) {
                    throw runtime;
                }
                throw new IOException(cause == null ? e.toString() : cause.toString());
            }
            return new Attrs(
                    (Boolean) directory.invoke(attrs),
                    (Boolean) regular.invoke(attrs),
                    (Long) size.invoke(attrs),
                    (FileTime) modified.invoke(attrs),
                    fileKey.invoke(attrs),
                    (FileTime) ctime.invoke(attrs));
        }
    }

    private static final FastAttributes FAST = FastAttributes.create();

    private static Attrs readAttrs(Path path) throws IOException {
        FastAttributes fast = FAST;
        if (fast != null) {
            try {
                return fast.read(path);
            } catch (IllegalArgumentException e) {
            } catch (ReflectiveOperationException e) {
            }
        }
        BasicFileAttributes attrs = Files.readAttributes(path, BasicFileAttributes.class);
        return new Attrs(attrs.isDirectory(), attrs.isRegularFile(), attrs.size(),
                attrs.lastModifiedTime(), attrs.fileKey(), null);
    }

    private record Resolution(boolean missing, boolean fallback, boolean directory, Archive archive) {
        static final Resolution MISSING = new Resolution(true, false, false, null);
        static final Resolution FALLBACK = new Resolution(false, true, false, null);
        static final Resolution DIRECTORY = new Resolution(false, false, true, null);

        static Resolution archive(Archive archive) {
            return new Resolution(false, false, false, archive);
        }
    }

    private static final class Slot {
        final Path path;
        final boolean cache;
        final boolean sourceOnly;
        volatile Resolution cached;

        Slot(Path path, boolean cache, boolean sourceOnly) {
            this.path = path;
            this.cache = cache;
            this.sourceOnly = sourceOnly;
        }

        Resolution resolve(Session session, int version) {
            if (!cache) {
                return resolveFresh(session, path, version);
            }
            Resolution current = cached;
            if (current != null && unchanged(session, path, current.archive())) {
                return current;
            }
            Resolution resolved = resolveFresh(session, path, version);
            if (resolved.archive() != null) {
                cached = resolved;
            } else if (current != null) {
                cached = null;
            }
            return resolved;
        }

        private boolean unchanged(Session session, Path path, Archive archive) {
            JarKey key = archive.key();
            try {
                Attrs attrs = readAttrs(path);
                if (attrs.directory() || !attrs.regular()
                        || attrs.size() != key.size()
                        || !attrs.modified().toInstant().equals(key.modified())
                        || !java.util.Objects.equals(attrs.fileKey(), key.fileKey())) {
                    return false;
                }
                if (attrs.ctime() != null) {
                    if (!java.util.Objects.equals(attrs.ctime(), key.changeKey())) {
                        return false;
                    }
                } else if (Boolean.TRUE.equals(unixCtime)) {
                    if (!java.util.Objects.equals(
                            Files.getAttribute(path, "unix:ctime"), key.changeKey())) {
                        return false;
                    }
                } else if (Boolean.FALSE.equals(unixCtime)) {
                    if (!java.util.Objects.equals(
                            session.fallbackKey(archive.real()), key.changeKey())) {
                        return false;
                    }
                } else {
                    return false;
                }
                if (archive.checkReal() && !path.toRealPath().equals(archive.real())) {
                    return false;
                }
                return true;
            } catch (IOException | RuntimeException e) {
                return false;
            }
        }
    }

    private static Resolution resolveFresh(Session session, Path path, int version) {
        try {
            Attrs attrs = readAttrs(path);
            if (attrs.directory()) {
                return Resolution.DIRECTORY;
            }
            if (!attrs.regular() || !archive(path)) {
                return Resolution.FALLBACK;
            }
            Path real = path.toRealPath();
            Object changeKey = attrs.ctime() != null ? attrs.ctime() : changeTime(session, real);
            JarKey key = new JarKey(real, attrs.size(), attrs.modified().toInstant(),
                    attrs.fileKey(), changeKey, versionFor(path, version));
            JarIndex index = index(key, real);
            if (index == null) {
                return Resolution.FALLBACK;
            }
            boolean checkReal = !path.isAbsolute() || !path.normalize().equals(real);
            return Resolution.archive(
                    new Archive(real, attrs.modified().toMillis(), key, index, checkReal));
        } catch (NoSuchFileException e) {
            return Resolution.MISSING;
        } catch (IOException | RuntimeException e) {
            return Resolution.FALLBACK;
        }
    }

    static Lookup find(Session session, Classpath classpath, String className, int version,
            boolean withNested) {
        String relative = className.replace('.', '/') + ".class";
        List<String> sourceCandidates = sourceCandidates(className);
        List<String> variants = withNested ? nestedVariants(className) : null;
        Existence nested = withNested ? Existence.ABSENT : Existence.UNKNOWN;
        Entry found = null;
        for (Slot slot : classpath.slots) {
            Resolution resolved = slot.resolve(session, version);
            if (resolved.missing()) {
                continue;
            }
            if (slot.sourceOnly) {
                if (resolved.fallback()) {
                    return new Lookup(null, false);
                }
                if (resolved.directory()) {
                    try {
                        for (String source : sourceCandidates) {
                            Boolean regular = regular(slot.path.resolve(source));
                            if (regular == null) {
                                return new Lookup(null, false);
                            }
                            if (regular) {
                                return new Lookup(null, false);
                            }
                        }
                    } catch (NoSuchFileException e) {
                        continue;
                    } catch (IOException | RuntimeException e) {
                        return new Lookup(null, false);
                    }
                    continue;
                }
                try {
                    JarIndex index = resolved.archive().index();
                    for (String source : sourceCandidates) {
                        if (index.sources.contains(source)) {
                            return new Lookup(null, false);
                        }
                    }
                } catch (RuntimeException e) {
                    return new Lookup(null, false);
                }
                continue;
            }
            if (resolved.directory()) {
                try {
                    if (classpath.sourcesOnClasspath) {
                        for (String source : sourceCandidates) {
                            Boolean regular = regular(slot.path.resolve(source));
                            if (regular == null) {
                                return new Lookup(null, false);
                            }
                            if (regular) {
                                return new Lookup(null, false);
                            }
                        }
                    }
                    if (found == null) {
                        Path file = slot.path.resolve(relative);
                        Boolean regular = regular(file);
                        if (regular == null) {
                            return new Lookup(null, false);
                        }
                        if (regular) {
                            BasicFileAttributes fileAttrs = Files.readAttributes(file, BasicFileAttributes.class);
                            found = new Entry(className, file.toUri(), fileAttrs.lastModifiedTime().toMillis(), file);
                        }
                    }
                    if (withNested && found == null && nested != Existence.PRESENT) {
                        for (String variant : variants) {
                            Boolean regular = regular(slot.path.resolve(variant));
                            if (regular == null) {
                                nested = Existence.UNKNOWN;
                            } else if (regular) {
                                nested = Existence.PRESENT;
                                break;
                            }
                        }
                    }
                } catch (NoSuchFileException e) {
                    continue;
                } catch (IOException | RuntimeException e) {
                    return new Lookup(null, false);
                }
                continue;
            }
            if (resolved.fallback()) {
                return new Lookup(null, false);
            }
            try {
                Archive archive = resolved.archive();
                JarIndex index = archive.index();
                if (classpath.sourcesOnClasspath && !index.sources.isEmpty()) {
                    for (String source : sourceCandidates) {
                        if (index.sources.contains(source)) {
                            return new Lookup(null, false);
                        }
                    }
                }
                if (found == null) {
                    String actual = index.classes.get(relative);
                    if (actual != null) {
                        URI uri = new URI("jar:" + archive.real().toUri() + "!/" + actual);
                        found = new Entry(className, uri, archive.modified(), archive.real(), archive.key(), actual);
                    }
                }
                if (withNested && found == null && nested != Existence.PRESENT) {
                    for (String variant : variants) {
                        if (index.classes.containsKey(variant)) {
                            nested = Existence.PRESENT;
                            break;
                        }
                    }
                }
            } catch (URISyntaxException | RuntimeException e) {
                return new Lookup(null, false);
            }
        }
        if (found != null) {
            try {
                found.bytes();
            } catch (IOException | RuntimeException e) {
                return new Lookup(null, false);
            }
        }
        return new Lookup(found, true, nested);
    }

    static PackageResult packageClasses(Session session, Classpath classpath, String packageName, int version) {
        String prefix = packageName.isEmpty() ? "" : packageName.replace('.', '/') + "/";
        LinkedHashMap<String, Entry> classes = new LinkedHashMap<>();
        Entry packageInfo = null;
        for (Slot slot : classpath.slots) {
            Resolution resolved = slot.resolve(session, version);
            if (resolved.missing()) {
                continue;
            }
            if (slot.sourceOnly) {
                if (resolved.fallback()) {
                    return PackageResult.fallback();
                }
                if (resolved.directory()) {
                    Path entry = slot.path;
                    try {
                        Path dir = packageName.isEmpty() ? entry : entry.resolve(prefix);
                        if (!Files.isDirectory(dir)) {
                            continue;
                        }
                        try (DirectoryStream<Path> stream = Files.newDirectoryStream(dir)) {
                            for (Path file : stream) {
                                String name = file.getFileName().toString();
                                BasicFileAttributes fileAttrs;
                                try {
                                    fileAttrs = Files.readAttributes(file, BasicFileAttributes.class);
                                } catch (NoSuchFileException e) {
                                    continue;
                                }
                                if (fileAttrs.isRegularFile() && name.endsWith(".java")) {
                                    return PackageResult.fallback();
                                }
                            }
                        }
                    } catch (NoSuchFileException e) {
                        continue;
                    } catch (IOException | RuntimeException e) {
                        return PackageResult.fallback();
                    }
                    continue;
                }
                try {
                    Archive archive = resolved.archive();
                    JarIndex index = archive.index();
                    String packageDir = prefix.isEmpty() ? "" : prefix.substring(0, prefix.length() - 1);
                    List<String> packageSources = index.sourcePackages.get(packageDir);
                    if (packageSources != null && !packageSources.isEmpty()) {
                        return PackageResult.fallback();
                    }
                } catch (RuntimeException e) {
                    return PackageResult.fallback();
                }
                continue;
            }
            if (resolved.directory()) {
                Path entry = slot.path;
                try {
                    Path dir = packageName.isEmpty() ? entry : entry.resolve(prefix);
                    if (!Files.isDirectory(dir)) {
                        continue;
                    }
                    try (DirectoryStream<Path> stream = Files.newDirectoryStream(dir)) {
                        for (Path file : stream) {
                            String name = file.getFileName().toString();
                            BasicFileAttributes fileAttrs;
                            try {
                                fileAttrs = Files.readAttributes(file, BasicFileAttributes.class);
                            } catch (NoSuchFileException e) {
                                continue;
                            }
                            if (!fileAttrs.isRegularFile()) {
                                continue;
                            }
                            boolean source = name.endsWith(".java");
                            if (source && !classpath.sourcesOnClasspath) {
                                continue;
                            }
                            if (fileAttrs.size() > MAX_ENTRY_BYTES) {
                                return PackageResult.fallback();
                            }
                            if (source) {
                                return PackageResult.fallback();
                            }
                            if (!name.endsWith(".class")) {
                                continue;
                            }
                            String simple = name.substring(0, name.length() - 6);
                            String qualified = packageName.isEmpty() ? simple : packageName + "." + simple;
                            if (simple.equals("package-info")) {
                                if (packageInfo == null) {
                                    packageInfo = new Entry(qualified, file.toUri(),
                                            fileAttrs.lastModifiedTime().toMillis(), file);
                                }
                                continue;
                            }
                            if (!javax.lang.model.SourceVersion.isIdentifier(simple)) {
                                continue;
                            }
                            if (!classes.containsKey(qualified)) {
                                classes.put(qualified, new Entry(qualified, file.toUri(),
                                        fileAttrs.lastModifiedTime().toMillis(), file));
                            }
                        }
                    }
                } catch (NoSuchFileException e) {
                    continue;
                } catch (IOException | RuntimeException e) {
                    return PackageResult.fallback();
                }
                continue;
            }
            if (resolved.fallback()) {
                return PackageResult.fallback();
            }
            try {
                Archive archive = resolved.archive();
                Path real = archive.real();
                JarKey key = archive.key();
                JarIndex index = archive.index();
                String packageDir = prefix.isEmpty() ? "" : prefix.substring(0, prefix.length() - 1);
                if (classpath.sourcesOnClasspath && !index.sourcePackages.isEmpty()) {
                    List<String> packageSources = index.sourcePackages.get(packageDir);
                    if (packageSources != null && !packageSources.isEmpty()) {
                        return PackageResult.fallback();
                    }
                }
                List<String> names = index.packages.get(packageDir);
                if (names != null) {
                    int start = packageDir.isEmpty() ? 0 : packageDir.length() + 1;
                    for (int i = names.size() - 1; i >= 0; i--) {
                        String base = names.get(i);
                        String rest = base.substring(start);
                        String simple = rest.substring(0, rest.length() - 6);
                        String qualified = packageName.isEmpty() ? simple : packageName + "." + simple;
                        String actual = index.classes.get(base);
                        if (actual == null) {
                            continue;
                        }
                        if (simple.equals("package-info")) {
                            if (packageInfo == null) {
                                URI uri = new URI("jar:" + real.toUri() + "!/" + actual);
                                packageInfo = new Entry(qualified, uri, archive.modified(),
                                        real, key, actual);
                            }
                            continue;
                        }
                        if (!javax.lang.model.SourceVersion.isIdentifier(simple)) {
                            continue;
                        }
                        if (!classes.containsKey(qualified)) {
                            URI uri = new URI("jar:" + real.toUri() + "!/" + actual);
                            classes.put(qualified, new Entry(qualified, uri, archive.modified(),
                                    real, key, actual));
                        }
                    }
                }
            } catch (URISyntaxException | RuntimeException e) {
                return PackageResult.fallback();
            }
        }
        return new PackageResult(new ArrayList<>(classes.values()), packageInfo, false);
    }

    static boolean bootPackage(String packageName) {
        Set<String> packages = bootPackages;
        if (packages == null) {
            synchronized (LOCK) {
                packages = bootPackages;
                if (packages == null) {
                    HashSet<String> names = new HashSet<>();
                    for (Module module : ModuleLayer.boot().modules()) {
                        names.addAll(module.getPackages());
                    }
                    packages = Set.copyOf(names);
                    bootPackages = packages;
                }
            }
        }
        return packages.contains(packageName);
    }

    static boolean ctSymContains(Session session, Path ctSym, String className) {
        CtSymIndex index = ctSymIndex(session, ctSym);
        if (index == null) {
            return false;
        }
        if (index.classes.contains(className.replace('.', '/'))) {
            return true;
        }
        for (String variant : nestedVariants(className)) {
            if (index.classes.contains(variant.substring(0, variant.length() - 6))) {
                return true;
            }
        }
        return false;
    }

    static boolean ctSymContainsPackage(Session session, Path ctSym, String packageName) {
        CtSymIndex index = ctSymIndex(session, ctSym);
        return index != null && index.packages.contains(packageName);
    }

    private static CtSymIndex ctSymIndex(Session session, Path ctSym) {
        try {
            Attrs attrs = readAttrs(ctSym);
            if (!attrs.regular()) {
                return null;
            }
            Path real = ctSym.toRealPath();
            Object changeKey = attrs.ctime() != null ? attrs.ctime() : changeTime(session, real);
            CtSymKey key = new CtSymKey(real, attrs.size(), attrs.modified().toInstant(),
                    attrs.fileKey(), changeKey);
            synchronized (LOCK) {
                if (key.equals(ctSymKey)) {
                    return ctSymIndex;
                }
            }
            Set<String> classes = new HashSet<>();
            Set<String> packages = new HashSet<>();
            try (ZipFile zip = new ZipFile(real.toFile())) {
                Enumeration<? extends ZipEntry> entries = zip.entries();
                while (entries.hasMoreElements()) {
                    String name = entries.nextElement().getName();
                    if (!name.endsWith(".sig")) {
                        continue;
                    }
                    int first = name.indexOf('/');
                    if (first <= 0) {
                        continue;
                    }
                    int second = name.indexOf('/', first + 1);
                    if (second < 0) {
                        continue;
                    }
                    String path = name.substring(second + 1);
                    String type = path.substring(0, path.length() - 4);
                    classes.add(type);
                    int slash = type.lastIndexOf('/');
                    if (slash > 0) {
                        packages.add(type.substring(0, slash).replace('/', '.'));
                    }
                }
            }
            CtSymIndex loaded = new CtSymIndex(classes, packages);
            synchronized (LOCK) {
                if (!key.equals(ctSymKey)) {
                    ctSymKey = key;
                    ctSymIndex = loaded;
                }
                return ctSymIndex;
            }
        } catch (IOException | RuntimeException e) {
            return null;
        }
    }

    private static Boolean regular(Path path) throws IOException {
        try {
            return Files.readAttributes(path, BasicFileAttributes.class).isRegularFile();
        } catch (NoSuchFileException e) {
            return false;
        }
    }

    private static List<String> sourceCandidates(String className) {
        String[] parts = className.split("\\.");
        List<String> out = new ArrayList<>();
        StringBuilder path = new StringBuilder();
        for (int i = 0; i < parts.length; i++) {
            if (i > 0) {
                path.append('/');
            }
            path.append(parts[i]);
            out.add(path + ".java");
        }
        return out;
    }

    private static List<String> nestedVariants(String className) {
        String[] parts = className.split("\\.");
        List<String> out = new ArrayList<>();
        if (parts.length < 2) {
            return out;
        }
        for (int split = 0; split < parts.length - 1; split++) {
            StringBuilder path = new StringBuilder();
            for (int i = 0; i < split; i++) {
                path.append(parts[i]).append('/');
            }
            for (int i = split; i < parts.length; i++) {
                if (i > split) {
                    path.append('$');
                }
                path.append(parts[i]);
            }
            path.append(".class");
            out.add(path.toString());
        }
        return out;
    }

    private static boolean archive(Path entry) {
        Path name = entry.getFileName();
        if (name == null) {
            return false;
        }
        String lower = name.toString().toLowerCase(Locale.ROOT);
        return lower.endsWith(".jar") || lower.endsWith(".zip");
    }

    private static int versionFor(Path entry, int version) {
        Path name = entry.getFileName();
        if (name != null && name.toString().endsWith(".jar")) {
            return version;
        }
        return 0;
    }

    private static Object changeTime(Session session, Path path) {
        if (!Boolean.FALSE.equals(unixCtime)) {
            try {
                Object value = Files.getAttribute(path, "unix:ctime");
                unixCtime = Boolean.TRUE;
                return value;
            } catch (IOException e) {
                return session.fallbackKey(path);
            } catch (RuntimeException e) {
                unixCtime = Boolean.FALSE;
            }
        }
        return session.fallbackKey(path);
    }

    private static Object zipChangeKey(Path path) {
        try (FileChannel channel = FileChannel.open(path, StandardOpenOption.READ)) {
            long size = channel.size();
            if (size < 22) {
                return null;
            }
            int tailSize = (int) Math.min(size, 65557);
            ByteBuffer tail = ByteBuffer.allocate(tailSize).order(ByteOrder.LITTLE_ENDIAN);
            readFully(channel, tail, size - tailSize);
            int eocd = -1;
            for (int i = tailSize - 22; i >= 0; i--) {
                if (tail.getInt(i) == 0x06054b50
                        && i + 22 + (tail.getShort(i + 20) & 0xffff) == tailSize) {
                    eocd = i;
                    break;
                }
            }
            if (eocd < 0) {
                return null;
            }
            long entries = tail.getShort(eocd + 10) & 0xffff;
            long cdSize = tail.getInt(eocd + 12) & 0xffffffffL;
            long cdOffset = tail.getInt(eocd + 16) & 0xffffffffL;
            if (entries == 0xffff || cdSize == 0xffffffffL || cdOffset == 0xffffffffL) {
                if (eocd < 20 || tail.getInt(eocd - 20) != 0x07064b50) {
                    return null;
                }
                long zip64Offset = tail.getLong(eocd - 12);
                if (zip64Offset < 0 || size < 56 || zip64Offset > size - 56) {
                    return null;
                }
                ByteBuffer record = ByteBuffer.allocate(56).order(ByteOrder.LITTLE_ENDIAN);
                readFully(channel, record, zip64Offset);
                if (record.getInt(0) != 0x06064b50) {
                    return null;
                }
                entries = record.getLong(32);
                cdSize = record.getLong(40);
                cdOffset = record.getLong(48);
            }
            if (cdOffset < 0 || cdSize < 0 || cdOffset > size || cdSize > size - cdOffset) {
                return null;
            }
            CRC32 crc = new CRC32();
            ByteBuffer buffer = ByteBuffer.allocate(8192);
            long position = cdOffset;
            long remaining = cdSize;
            while (remaining > 0) {
                int chunk = (int) Math.min(buffer.capacity(), remaining);
                buffer.clear().limit(chunk);
                readFully(channel, buffer, position);
                crc.update(buffer.array(), 0, chunk);
                position += chunk;
                remaining -= chunk;
            }
            return new ZipChangeKey(cdOffset, cdSize, entries, crc.getValue());
        } catch (IOException | RuntimeException e) {
            return null;
        }
    }

    private static void readFully(FileChannel channel, ByteBuffer buffer, long position) throws IOException {
        while (buffer.hasRemaining()) {
            int read = channel.read(buffer, position + buffer.position());
            if (read <= 0) {
                throw new IOException("short read");
            }
        }
    }

    private static JarIndex index(JarKey key, Path path) {
        synchronized (LOCK) {
            JarIndex cached = JARS.get(key);
            if (cached != null) {
                return cached;
            }
        }
        JarIndex built = build(path, key.version());
        if (built == null) {
            return null;
        }
        synchronized (LOCK) {
            JarIndex cached = JARS.get(key);
            if (cached != null) {
                return cached;
            }
            JARS.put(key, built);
            jarEntries += built.classes.size() + built.sources.size();
            while (JARS.size() > MAX_JARS || jarEntries > MAX_CLASSES) {
                var iterator = JARS.entrySet().iterator();
                if (!iterator.hasNext()) {
                    break;
                }
                var eldest = iterator.next();
                jarEntries -= eldest.getValue().classes.size() + eldest.getValue().sources.size();
                iterator.remove();
            }
            return built;
        }
    }

    private static JarIndex build(Path path, int version) {
        try (JarFile jar = new JarFile(path.toFile(), false, ZipFile.OPEN_READ)) {
            Manifest manifest = jar.getManifest();
            boolean multi = false;
            if (manifest != null) {
                String value = manifest.getMainAttributes().getValue("Multi-Release");
                multi = value != null && value.equalsIgnoreCase("true");
            }
            boolean allowVersions = multi && version >= 9;
            LinkedHashMap<String, String> classes = new LinkedHashMap<>();
            Map<String, String> versioned = allowVersions ? new LinkedHashMap<>() : null;
            Map<String, Integer> best = allowVersions ? new LinkedHashMap<>() : null;
            Set<String> sources = new HashSet<>();
            Map<String, List<String>> packages = new java.util.HashMap<>();
            Map<String, List<String>> sourcePackages = new java.util.HashMap<>();
            Enumeration<JarEntry> entries = jar.entries();
            String prefix = "META-INF/versions/";
            while (entries.hasMoreElements()) {
                String name = entries.nextElement().getName();
                if (name.startsWith(prefix)) {
                    if (!allowVersions) {
                        continue;
                    }
                    int slash = name.indexOf('/', prefix.length());
                    if (slash < 0) {
                        continue;
                    }
                    int v;
                    try {
                        v = Integer.parseInt(name.substring(prefix.length(), slash));
                    } catch (NumberFormatException e) {
                        continue;
                    }
                    if (v < 9 || v > version) {
                        continue;
                    }
                    String baseName = name.substring(slash + 1);
                    if (baseName.startsWith("META-INF/")) {
                        continue;
                    }
                    if (baseName.endsWith(".java")) {
                        sources.add(baseName);
                        sourcePackages.computeIfAbsent(packageDir(baseName), key -> new ArrayList<>()).add(baseName);
                        continue;
                    }
                    if (!baseName.endsWith(".class")) {
                        continue;
                    }
                    Integer previous = best.get(baseName);
                    if (previous == null || previous < v) {
                        best.put(baseName, v);
                        versioned.put(baseName, name);
                    }
                } else if (name.endsWith(".class") && !name.startsWith("META-INF/")) {
                    if (!classes.containsKey(name)) {
                        classes.put(name, name);
                        packages.computeIfAbsent(packageDir(name), key -> new ArrayList<>()).add(name);
                    }
                } else if (name.endsWith(".java") && !name.startsWith("META-INF/")) {
                    sources.add(name);
                    sourcePackages.computeIfAbsent(packageDir(name), key -> new ArrayList<>()).add(name);
                }
            }
            if (versioned != null) {
                for (Map.Entry<String, String> entry : versioned.entrySet()) {
                    String base = entry.getKey();
                    if (!classes.containsKey(base)) {
                        packages.computeIfAbsent(packageDir(base), key -> new ArrayList<>()).add(base);
                    }
                    classes.put(base, entry.getValue());
                }
            }
            return new JarIndex(classes, sources, packages, sourcePackages);
        } catch (IOException | RuntimeException e) {
            return null;
        }
    }

    private static String packageDir(String path) {
        int slash = path.lastIndexOf('/');
        return slash < 0 ? "" : path.substring(0, slash);
    }

    private static byte[] readFile(Path path) {
        try {
            if (Files.size(path) > MAX_ENTRY_BYTES) {
                return null;
            }
            try (InputStream input = Files.newInputStream(path)) {
                return limited(input, MAX_ENTRY_BYTES);
            }
        } catch (IOException | RuntimeException e) {
            return null;
        }
    }

    private static byte[] readJar(Path path, JarKey key, String entryName) {
        ByteKey cacheKey = new ByteKey(key, entryName);
        synchronized (LOCK) {
            byte[] cached = BYTES.get(cacheKey);
            if (cached != null) {
                return cached;
            }
        }
        byte[] read;
        try (ZipFile zip = new ZipFile(path.toFile())) {
            ZipEntry entry = zip.getEntry(entryName);
            if (entry == null || entry.getSize() > MAX_ENTRY_BYTES) {
                return null;
            }
            try (InputStream input = zip.getInputStream(entry)) {
                read = limited(input, MAX_ENTRY_BYTES);
            }
        } catch (IOException | RuntimeException e) {
            return null;
        }
        if (read == null) {
            return null;
        }
        synchronized (LOCK) {
            byte[] cached = BYTES.get(cacheKey);
            if (cached != null) {
                return cached;
            }
            BYTES.put(cacheKey, read);
            byteCount += read.length;
            while (byteCount > MAX_BYTES || BYTES.size() > 4096) {
                var iterator = BYTES.entrySet().iterator();
                if (!iterator.hasNext()) {
                    break;
                }
                var eldest = iterator.next();
                byteCount -= eldest.getValue().length;
                iterator.remove();
            }
            return read;
        }
    }

    private static byte[] limited(InputStream input, int max) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] buffer = new byte[8192];
        int total = 0;
        while (true) {
            int read = input.read(buffer);
            if (read < 0) {
                return out.toByteArray();
            }
            total += read;
            if (total > max) {
                return null;
            }
            out.write(buffer, 0, read);
        }
    }
}
