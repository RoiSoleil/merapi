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
import javax.tools.JavaFileObject;

final class ClasspathIndex {
    static final class Entry {
        final String qualifiedName;
        final URI uri;
        final long modified;
        private final Path directory;
        private final Path jar;
        private final JarKey key;
        private final String jarEntry;
        private final String virtualPath;
        private final Path userJar;
        private final String jarName;
        private final long entryModified;
        private byte[] bytes;

        Entry(String qualifiedName, URI uri, long modified, Path directory) {
            this.qualifiedName = qualifiedName;
            this.uri = uri;
            this.modified = modified;
            this.directory = directory;
            this.jar = null;
            this.key = null;
            this.jarEntry = null;
            this.virtualPath = null;
            this.userJar = null;
            this.jarName = null;
            this.entryModified = modified;
        }

        Entry(String qualifiedName, URI uri, long modified, Path jar, JarKey key, String jarEntry) {
            this.qualifiedName = qualifiedName;
            this.uri = uri;
            this.modified = modified;
            this.directory = null;
            this.jar = jar;
            this.key = key;
            this.jarEntry = jarEntry;
            this.virtualPath = jarEntry;
            this.userJar = null;
            this.jarName = null;
            this.entryModified = modified;
        }

        Entry(String qualifiedName, URI uri, long modified, Path jar, JarKey key, String jarEntry,
                String virtualPath, Path userJar, long entryModified) {
            this.qualifiedName = qualifiedName;
            this.uri = uri;
            this.modified = modified;
            this.directory = null;
            this.jar = jar;
            this.key = key;
            this.jarEntry = jarEntry;
            this.virtualPath = virtualPath;
            this.userJar = userJar;
            this.jarName = userJar == null ? null : userJar.toString();
            this.entryModified = entryModified;
        }

        String virtualPath() {
            return virtualPath == null ? jarEntry : virtualPath;
        }

        Path userJarPath() {
            return userJar == null ? jar : userJar;
        }

        String jarName() {
            return jarName != null ? jarName : jar == null ? null : jar.toString();
        }

        long entryModified() {
            return entryModified;
        }

        Path jarRealPath() {
            return jar;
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

    private record Item(String actual, long modified) {}

    private static final class VersionedEntry {
        final String path;
        int maxVersion;
        Item item;

        VersionedEntry(String path, int maxVersion, Item item) {
            this.path = path;
            this.maxVersion = maxVersion;
            this.item = item;
        }
    }

    private record Alias(String path, int version, int order) {}

    private static final class JarIndex {
        final LinkedHashMap<String, Item> entries;
        final Map<String, List<String>> packages;
        final boolean hasSources;

        JarIndex(LinkedHashMap<String, Item> entries, Map<String, List<String>> packages,
                boolean hasSources) {
            this.entries = entries;
            this.packages = packages;
            this.hasSources = hasSources;
        }

        boolean hasSource(String path) {
            return path.endsWith(".java") && entries.containsKey(path);
        }

        boolean hasSourceIn(String packageDir) {
            if (!hasSources) {
                return false;
            }
            List<String> names = packages.get(packageDir);
            if (names == null) {
                return false;
            }
            for (String name : names) {
                if (name.endsWith(".java")) {
                    return true;
                }
            }
            return false;
        }
    }

    static final class Segment {
        final Path directory;
        final List<Entry> entries;

        Segment(Path directory, List<Entry> entries) {
            this.directory = directory;
            this.entries = entries;
        }
    }

    static final class PackageListing {
        final List<Segment> segments;
        final boolean fallback;

        PackageListing(List<Segment> segments, boolean fallback) {
            this.segments = segments;
            this.fallback = fallback;
        }
    }

    static final class FileLookup {
        final Entry entry;
        final boolean fallback;
        final boolean directory;

        FileLookup(Entry entry, boolean fallback, boolean directory) {
            this.entry = entry;
            this.fallback = fallback;
            this.directory = directory;
        }

        static FileLookup found(Entry entry) {
            return new FileLookup(entry, false, false);
        }

        static FileLookup fallback() {
            return new FileLookup(null, true, false);
        }

        static FileLookup directory() {
            return new FileLookup(null, false, true);
        }

        static FileLookup none() {
            return new FileLookup(null, false, false);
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

    static final int MAX_JARS = 512;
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
            this(paths, sources, sourcesOnClasspath, false);
        }

        Classpath(List<Path> paths, List<Path> sources, boolean sourcesOnClasspath,
                boolean frozen) {
            this.sourcesOnClasspath = sourcesOnClasspath;
            this.slots = new Slot[paths.size() + sources.size()];
            boolean cache = paths.size() <= MAX_JARS;
            int index = 0;
            for (Path path : paths) {
                slots[index++] = new Slot(path, cache, false, frozen);
            }
            for (Path path : sources) {
                slots[index++] = new Slot(path, false, true, frozen);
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
        final boolean frozen;
        volatile Resolution cached;

        Slot(Path path, boolean cache, boolean sourceOnly, boolean frozen) {
            this.path = path;
            this.cache = cache;
            this.sourceOnly = sourceOnly;
            this.frozen = frozen;
        }

        Resolution resolve(Session session, int version) {
            if (frozen) {
                Resolution current = cached;
                if (current != null) {
                    return current;
                }
                Resolution resolved = resolveFresh(session, path, version);
                cached = resolved;
                return resolved;
            }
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
                        if (index.hasSource(source)) {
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
                if (classpath.sourcesOnClasspath && index.hasSources) {
                    for (String source : sourceCandidates) {
                        if (index.hasSource(source)) {
                            return new Lookup(null, false);
                        }
                    }
                }
                if (found == null) {
                    Item item = index.entries.get(relative);
                    if (item != null) {
                        String actual = item.actual();
                        URI uri = new URI("jar:" + archive.real().toUri() + "!/" + actual);
                        found = new Entry(className, uri, archive.modified(), archive.real(), archive.key(), actual);
                    }
                }
                if (withNested && found == null && nested != Existence.PRESENT) {
                    for (String variant : variants) {
                        if (index.entries.containsKey(variant)) {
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
                    if (index.hasSourceIn(packageDir)) {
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
                if (classpath.sourcesOnClasspath && index.hasSourceIn(packageDir)) {
                    return PackageResult.fallback();
                }
                List<String> names = index.packages.get(packageDir);
                if (names != null) {
                    int start = packageDir.isEmpty() ? 0 : packageDir.length() + 1;
                    for (String base : names) {
                        if (!base.endsWith(".class")) {
                            continue;
                        }
                        String rest = base.substring(start);
                        String simple = rest.substring(0, rest.length() - 6);
                        String qualified = packageName.isEmpty() ? simple : packageName + "." + simple;
                        Item item = index.entries.get(base);
                        if (item == null) {
                            continue;
                        }
                        String actual = item.actual();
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

    static PackageListing listPackage(Session session, Classpath classpath, String packageName,
            int version, Set<JavaFileObject.Kind> kinds) {
        List<Segment> segments = new ArrayList<>();
        String packageDir = packageName.isEmpty() ? "" : packageName.replace('.', '/');
        for (Slot slot : classpath.slots) {
            Resolution resolved = slot.resolve(session, version);
            if (resolved.missing()) {
                continue;
            }
            if (resolved.fallback()) {
                return new PackageListing(null, true);
            }
            if (resolved.directory()) {
                segments.add(new Segment(slot.path, null));
                continue;
            }
            try {
                Archive archive = resolved.archive();
                JarIndex index = archive.index();
                List<String> names = index.packages.get(packageDir);
                if (names == null || names.isEmpty()) {
                    continue;
                }
                List<Entry> entries = new ArrayList<>();
                for (String base : names) {
                    JavaFileObject.Kind kind = kindOf(base);
                    if (!kinds.contains(kind)) {
                        continue;
                    }
                    Item item = index.entries.get(base);
                    if (item == null) {
                        continue;
                    }
                    URI uri = archiveUri(slot.path, item.actual());
                    entries.add(new Entry(binaryName(base), uri, archive.modified(),
                            archive.real(), archive.key(), item.actual(), base, slot.path,
                            item.modified()));
                }
                if (!entries.isEmpty()) {
                    segments.add(new Segment(null, entries));
                }
            } catch (URISyntaxException | RuntimeException e) {
                return new PackageListing(null, true);
            }
        }
        return new PackageListing(segments, false);
    }

    static FileLookup file(Session session, Classpath classpath, String packageName,
            String relativeName, int version) {
        String packageDir = packageName.isEmpty() ? "" : packageName.replace('.', '/');
        String virtual = packageDir.isEmpty() ? relativeName : packageDir + "/" + relativeName;
        for (Slot slot : classpath.slots) {
            Resolution resolved = slot.resolve(session, version);
            if (resolved.missing()) {
                continue;
            }
            if (resolved.fallback()) {
                return FileLookup.fallback();
            }
            if (resolved.directory()) {
                try {
                    Path file = packageDir.isEmpty() ? slot.path.resolve(relativeName)
                            : slot.path.resolve(packageDir).resolve(relativeName);
                    if (Files.exists(file)) {
                        return FileLookup.directory();
                    }
                } catch (RuntimeException e) {
                    return FileLookup.directory();
                }
                continue;
            }
            try {
                Archive archive = resolved.archive();
                JarIndex index = archive.index();
                if (!validPackageDir(packageDir(virtual))) {
                    continue;
                }
                Item item = index.entries.get(virtual);
                if (item == null) {
                    continue;
                }
                URI uri = archiveUri(slot.path, item.actual());
                return FileLookup.found(new Entry(binaryName(virtual), uri, archive.modified(),
                        archive.real(), archive.key(), item.actual(), virtual,
                        slot.path, item.modified()));
            } catch (URISyntaxException | RuntimeException e) {
                return FileLookup.fallback();
            }
        }
        return FileLookup.none();
    }

    private static JavaFileObject.Kind kindOf(String path) {
        int slash = path.lastIndexOf('/');
        String name = slash < 0 ? path : path.substring(slash + 1);
        if (name.endsWith(JavaFileObject.Kind.CLASS.extension)) {
            return JavaFileObject.Kind.CLASS;
        }
        if (name.endsWith(JavaFileObject.Kind.SOURCE.extension)) {
            return JavaFileObject.Kind.SOURCE;
        }
        if (name.endsWith(JavaFileObject.Kind.HTML.extension)) {
            return JavaFileObject.Kind.HTML;
        }
        return JavaFileObject.Kind.OTHER;
    }

    private static String binaryName(String path) {
        int dot = path.lastIndexOf('.');
        String base = dot < 0 ? path : path.substring(0, dot);
        return base.replace('/', '.');
    }

    private static URI archiveUri(Path userJar, String actual) throws URISyntaxException {
        String base = decodeUri(userJar.toUri().toString());
        String entry = actual.startsWith("/") ? actual : "/" + actual;
        return new URI("jar", base + "!" + entry, null);
    }

    private static String decodeUri(String s) {
        int n = s.length();
        if (n == 0 || s.indexOf('%') < 0) {
            return s;
        }
        StringBuilder sb = new StringBuilder(n);
        byte[] bytes = new byte[n];
        boolean brackets = false;
        for (int i = 0; i < n;) {
            char c = s.charAt(i);
            if (c == '[') {
                brackets = true;
            } else if (brackets && c == ']') {
                brackets = false;
            }
            if (c != '%' || brackets) {
                sb.append(c);
                i++;
                continue;
            }
            int count = 0;
            while (c == '%') {
                bytes[count++] = (byte) (((hex(s.charAt(i + 1)) & 0xf) << 4) | (hex(s.charAt(i + 2)) & 0xf));
                i += 3;
                if (i >= n) {
                    break;
                }
                c = s.charAt(i);
            }
            sb.append(new String(bytes, 0, count, java.nio.charset.StandardCharsets.UTF_8));
        }
        return sb.toString();
    }

    private static int hex(char c) {
        if (c >= '0' && c <= '9') {
            return c - '0';
        }
        if (c >= 'A' && c <= 'F') {
            return c - 'A' + 10;
        }
        return c - 'a' + 10;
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
            jarEntries += built.entries.size();
            while (JARS.size() > MAX_JARS || jarEntries > MAX_CLASSES) {
                var iterator = JARS.entrySet().iterator();
                if (!iterator.hasNext()) {
                    break;
                }
                var eldest = iterator.next();
                jarEntries -= eldest.getValue().entries.size();
                iterator.remove();
            }
            return built;
        }
    }

    private static JarIndex build(Path path, int version) {
        try (JarFile jar = new JarFile(path.toFile(), false, ZipFile.OPEN_READ)) {
            JarEntry manifestEntry = null;
            LinkedHashMap<String, Item> entries = new LinkedHashMap<>();
            Map<String, VersionedEntry> versioned = null;
            Map<Integer, LinkedHashMap<String, Item>> versionEntries = null;
            Map<String, List<String>> packages = new java.util.HashMap<>();
            boolean hasSources = false;
            Enumeration<JarEntry> jarEntries = jar.entries();
            String prefix = "META-INF/versions/";
            while (jarEntries.hasMoreElements()) {
                JarEntry entry = jarEntries.nextElement();
                String name = entry.getName();
                if (invalidEntryPath(name)) {
                    return null;
                }
                if (name.endsWith("/")) {
                    if (name.substring(0, name.length() - 1).equals("META-INF/MANIFEST.MF")) {
                        return null;
                    }
                    continue;
                }
                if (name.equals("META-INF/MANIFEST.MF")) {
                    manifestEntry = entry;
                }
                if (version > 0 && name.startsWith(prefix)) {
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
                    if (v > version) {
                        continue;
                    }
                    String baseName = name.substring(slash + 1);
                    if (baseName.isEmpty() || baseName.startsWith("META-INF/")) {
                        continue;
                    }
                    Item item = new Item(name, entry.getTime());
                    if (versionEntries == null) {
                        versionEntries = new java.util.HashMap<>();
                        versioned = new java.util.HashMap<>();
                    }
                    LinkedHashMap<String, Item> perVersion =
                            versionEntries.computeIfAbsent(v, key -> new LinkedHashMap<>());
                    perVersion.put(baseName, item);
                    VersionedEntry current = versioned.get(baseName);
                    if (current == null) {
                        versioned.put(baseName, new VersionedEntry(baseName, v, item));
                    } else if (v >= current.maxVersion) {
                        current.maxVersion = v;
                        current.item = item;
                    }
                    continue;
                }
                if (name.startsWith("META-INF/")) {
                    continue;
                }
                boolean fresh = !entries.containsKey(name);
                entries.put(name, new Item(name, entry.getTime()));
                if (fresh) {
                    if (name.endsWith(".java")) {
                        hasSources = true;
                    }
                    String packageDir = packageDir(name);
                    if (validPackageDir(packageDir)) {
                        packages.computeIfAbsent(packageDir, key -> new ArrayList<>()).add(name);
                    }
                }
            }
            boolean multi = false;
            if (manifestEntry != null) {
                try (InputStream input = jar.getInputStream(manifestEntry)) {
                    Manifest manifest = new Manifest(input);
                    String value = manifest.getMainAttributes().getValue("Multi-Release");
                    multi = value != null && value.equalsIgnoreCase("true");
                }
            }
            Map<String, List<Alias>> aliases = null;
            if (multi && version > 0 && versioned != null && versionEntries != null) {
                Set<String> baseFiles = new java.util.HashSet<>(entries.keySet());
                for (VersionedEntry entry : versioned.values()) {
                    if (baseFiles.contains(entry.path)) {
                        entries.put(entry.path, entry.item);
                        if (entry.path.endsWith(".java")) {
                            hasSources = true;
                        }
                    }
                }
                List<Integer> versions = new ArrayList<>(versionEntries.keySet());
                versions.sort(java.util.Comparator.reverseOrder());
                for (int v : versions) {
                    int order = 0;
                    for (String base : versionEntries.get(v).keySet()) {
                        order++;
                        if (baseFiles.contains(base)) {
                            continue;
                        }
                        VersionedEntry best = versioned.get(base);
                        entries.put(base, best.item);
                        if (base.endsWith(".java")) {
                            hasSources = true;
                        }
                        String packageDir = packageDir(base);
                        if (validPackageDir(packageDir)) {
                            if (aliases == null) {
                                aliases = new java.util.HashMap<>();
                            }
                            aliases.computeIfAbsent(packageDir, key -> new ArrayList<>())
                                    .add(new Alias(base, v, order));
                        }
                    }
                }
            }
            for (List<String> names : packages.values()) {
                java.util.Collections.reverse(names);
            }
            if (aliases != null) {
                for (Map.Entry<String, List<Alias>> entry : aliases.entrySet()) {
                    List<Alias> list = new ArrayList<>(entry.getValue());
                    list.sort((first, second) -> {
                        int byVersion = Integer.compare(second.version, first.version);
                        if (byVersion != 0) {
                            return byVersion;
                        }
                        return Integer.compare(first.order, second.order);
                    });
                    List<String> base = packages.get(entry.getKey());
                    List<String> names = new ArrayList<>(
                            list.size() + (base == null ? 0 : base.size()));
                    for (Alias alias : list) {
                        names.add(alias.path);
                    }
                    if (base != null) {
                        names.addAll(base);
                    }
                    packages.put(entry.getKey(), names);
                }
            }
            return new JarIndex(entries, packages, hasSources);
        } catch (IOException | RuntimeException e) {
            return null;
        }
    }

    private static boolean invalidEntryPath(String path) {
        if (path.isEmpty()) {
            return true;
        }
        int start = 0;
        int length = path.length();
        while (true) {
            int slash = path.indexOf('/', start);
            int end = slash < 0 ? length : slash;
            int size = end - start;
            if (size == 0 && slash >= 0) {
                return true;
            }
            if (size == 1 && path.charAt(start) == '.') {
                return true;
            }
            if (size == 2 && path.charAt(start) == '.' && path.charAt(start + 1) == '.') {
                return true;
            }
            if (slash < 0) {
                return false;
            }
            start = slash + 1;
        }
    }

    private static boolean validPackageDir(String packageDir) {
        if (packageDir.isEmpty()) {
            return true;
        }
        if (packageDir.indexOf('/') < 0) {
            return javax.lang.model.SourceVersion.isIdentifier(packageDir);
        }
        int start = 0;
        while (true) {
            int slash = packageDir.indexOf('/', start);
            String part = slash < 0 ? packageDir.substring(start)
                    : packageDir.substring(start, slash);
            if (!javax.lang.model.SourceVersion.isIdentifier(part)) {
                return false;
            }
            if (slash < 0) {
                return true;
            }
            start = slash + 1;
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
