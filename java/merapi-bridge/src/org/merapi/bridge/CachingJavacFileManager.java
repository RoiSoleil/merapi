package org.merapi.bridge;

import com.sun.tools.javac.api.ClientCodeWrapper;
import com.sun.tools.javac.file.CacheFSInfo;
import com.sun.tools.javac.file.FSInfo;
import com.sun.tools.javac.file.JavacFileManager;
import com.sun.tools.javac.file.PathFileObject;
import com.sun.tools.javac.jvm.Target;
import com.sun.tools.javac.main.Option;
import com.sun.tools.javac.util.Context;
import com.sun.tools.javac.util.Log;
import com.sun.tools.javac.util.Options;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.io.PrintWriter;
import java.io.Reader;
import java.io.Writer;
import java.net.URI;
import java.net.URLClassLoader;
import java.nio.ByteBuffer;
import java.nio.CharBuffer;
import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.nio.file.DirectoryStream;
import java.nio.file.FileVisitOption;
import java.nio.file.FileVisitResult;
import java.nio.file.Files;
import java.nio.file.InvalidPathException;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.SimpleFileVisitor;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.Collections;
import java.util.Comparator;
import java.util.EnumSet;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.function.BooleanSupplier;
import javax.lang.model.element.Modifier;
import javax.lang.model.element.NestingKind;
import javax.tools.DiagnosticListener;
import javax.tools.FileObject;
import javax.tools.JavaFileManager;
import javax.tools.JavaFileObject;
import javax.tools.SimpleJavaFileObject;
import javax.tools.StandardJavaFileManager;
import javax.tools.StandardLocation;

@ClientCodeWrapper.Trusted
final class CachingJavacFileManager extends JavacFileManager {
    private final ClasspathIndex.Session session = new ClasspathIndex.Session();
    private final Context ownContext;
    private boolean enabled;
    private int version;
    private boolean sortForward;
    private boolean sortReverse;
    private ClasspathIndex.Classpath classpath;
    private List<Path> classpathPaths = List.of();
    private boolean classpathArchives;
    private boolean classpathKnown;
    private ClasspathIndex.Classpath sourcepath;
    private List<Path> sourcepathPaths = List.of();
    private boolean sourcepathArchives;
    private boolean sourcepathKnown;
    private Options taskOptions;
    private JavacFileManager pathFiles;
    private final Map<JavaFileManager.Location, ClassLoader> probeLoaders = new HashMap<>();
    private final List<ClassLoader> ownedLoaders = new ArrayList<>();
    private ProcessorLoaders.Mode loaderMode = ProcessorLoaders.Mode.OFF;
    private ProcessorLoaders.Lease lease;
    private final List<ProcessorLoader> compilationLoaders = new ArrayList<>();
    private boolean reusable;
    private boolean entered;
    private final Map<Path, Path> canonicalRoots = new HashMap<>();
    private final DirectoryNames directories = new DirectoryNames();

    private final SharedFSInfo shared;

    private CachingJavacFileManager(Context context, boolean register, Charset charset,
            SharedFSInfo shared) {
        super(context, register, charset);
        this.ownContext = context;
        this.shared = shared;
    }

    void installFSInfo(Context context) {
        if (context.get(FSInfo.class) == null) {
            context.put(FSInfo.class, shared);
        }
    }

    private static final ThreadLocal<ByteArrayOutputStream> INTERCEPTED = new ThreadLocal<>();

    BooleanSupplier intercepted = () -> false;

    private final class ProcessorLoader extends ProcessorLoaders.Compilation {
        static {
            registerAsParallelCapable();
        }

        ProcessorLoader(java.net.URL[] urls, ClassLoader parent, ProcessorLoaders.Mode mode) {
            super(urls, parent, mode);
        }

        @Override
        public void close() throws IOException {
            if (!intercepted.getAsBoolean()) {
                super.close();
            }
        }

        @Override
        void release(boolean reusable) {
            if (!intercepted.getAsBoolean()) {
                super.release(reusable);
            }
        }

        @Override
        Object stamp(Path path) {
            Object known = ownContext.get(FSInfo.class) instanceof SharedFSInfo files ? files.known(path) : null;
            return known == null ? super.stamp(path) : known;
        }
    }

    static byte[] intercept(JavaFileManager outputs, String name, byte[] bytes) throws IOException {
        ByteArrayOutputStream written = new ByteArrayOutputStream(bytes.length);
        INTERCEPTED.set(written);
        try (OutputStream out = outputs.getJavaFileForOutput(StandardLocation.CLASS_OUTPUT, name,
                JavaFileObject.Kind.CLASS, null).openOutputStream()) {
            out.write(bytes);
        } finally {
            INTERCEPTED.remove();
        }
        return written.toByteArray();
    }

    @Override
    public JavaFileObject getJavaFileForOutput(JavaFileManager.Location location, String className,
            JavaFileObject.Kind kind, FileObject sibling) throws IOException {
        ByteArrayOutputStream written = INTERCEPTED.get();
        if (written == null) {
            directories.changed();
            return track(super.getJavaFileForOutput(location, className, kind, sibling));
        }
        return new SimpleJavaFileObject(URI.create("mem:///" + className.replace('.', '/') + kind.extension), kind) {
            @Override
            public OutputStream openOutputStream() {
                return written;
            }
        };
    }

    private static final boolean LISTED_ATTRIBUTES = java.io.File.separatorChar == '\\';

    private static final Option[] DISABLED_OPTIONS = {
        Option.MODULE,
        Option.MODULE_SOURCE_PATH,
        Option.MODULE_PATH,
        Option.UPGRADE_MODULE_PATH,
        Option.PATCH_MODULE,
        Option.PROCESSOR_MODULE_PATH,
        Option.SYSTEM,
        Option.ADD_MODULES,
        Option.LIMIT_MODULES,
        Option.BOOT_CLASS_PATH,
        Option.XBOOTCLASSPATH,
        Option.XBOOTCLASSPATH_PREPEND,
        Option.XBOOTCLASSPATH_APPEND,
        Option.EXTDIRS,
        Option.ENDORSEDDIRS,
        Option.PROFILE,
    };

    private static final StandardLocation[] MODULE_LOCATIONS = {
        StandardLocation.MODULE_PATH,
        StandardLocation.UPGRADE_MODULE_PATH,
        StandardLocation.PATCH_MODULE_PATH,
        StandardLocation.MODULE_SOURCE_PATH,
        StandardLocation.ANNOTATION_PROCESSOR_MODULE_PATH,
    };

    static StandardJavaFileManager create(DiagnosticListener<? super JavaFileObject> listener) {
        Context context = new Context();
        context.put(Locale.class, (Locale) null);
        if (listener != null) {
            context.put(DiagnosticListener.class, listener);
        }
        context.put(Log.errKey, new PrintWriter(System.err, true));
        SharedFSInfo shared = SharedFSInfo.register(context);
        return new CachingJavacFileManager(context, true, null, shared);
    }

    static final class SharedFSInfo extends CacheFSInfo {
        private static final int MAX_SHARED = 4096;
        private static final java.util.LinkedHashMap<Path, Shared> SHARED =
                new java.util.LinkedHashMap<>(64, 0.75f, true);
        private final Map<Path, List<Path>> jarClassPaths = new HashMap<>();
        private final Map<Path, Object> stamps = new HashMap<>();

        private record Shared(Object stamp, List<Path> paths) {}

        static SharedFSInfo register(Context context) {
            SharedFSInfo info = new SharedFSInfo();
            context.put(FSInfo.class, info);
            return info;
        }

        @Override
        public Path getCanonicalFile(Path file) {
            Path known = canonicalPathCache.get(file);
            if (known == null) {
                try {
                    known = Host.realPath(file);
                } catch (IOException e) {
                    known = file.toAbsolutePath().normalize();
                }
                canonicalPathCache.put(file, known);
            }
            return known;
        }

        @Override
        public List<Path> getJarClassPath(Path file) throws IOException {
            synchronized (jarClassPaths) {
                List<Path> known = jarClassPaths.get(file);
                if (known == null) {
                    known = shared(file);
                    jarClassPaths.put(file, known);
                }
                return known;
            }
        }

        Object known(Path file) {
            synchronized (jarClassPaths) {
                return stamps.get(file);
            }
        }

        private List<Path> shared(Path file) throws IOException {
            Object stamp = stamp(file);
            if (stamp != null) {
                synchronized (SHARED) {
                    Shared cached = SHARED.get(file);
                    if (cached != null && cached.stamp().equals(stamp)) {
                        stamps.put(file, stamp);
                        return cached.paths();
                    }
                }
            }
            List<Path> read = super.getJarClassPath(file);
            if (stamp == null || !stamp.equals(stamp(file))) {
                return read;
            }
            stamps.put(file, stamp);
            List<Path> paths = List.copyOf(read);
            synchronized (SHARED) {
                SHARED.put(file, new Shared(stamp, paths));
                while (SHARED.size() > MAX_SHARED) {
                    var iterator = SHARED.entrySet().iterator();
                    iterator.next();
                    iterator.remove();
                }
            }
            return paths;
        }

        static Object stamp(Path file) {
            if (file.getFileSystem() != java.nio.file.FileSystems.getDefault()) {
                return null;
            }
            try {
                Map<String, Object> attrs = Files.readAttributes(file,
                        "unix:isRegularFile,size,lastModifiedTime,fileKey,ctime");
                return Boolean.TRUE.equals(attrs.get("isRegularFile")) ? attrs : null;
            } catch (UnsupportedOperationException e) {
                return Host.stamp(file);
            } catch (IOException | RuntimeException e) {
                return null;
            }
        }
    }

    void configure(Context context, ProcessorLoaders.Mode loaders) {
        try {
            Options options = Options.instance(context);
            taskOptions = options;
            loaderMode = loaders;
            if (disabled(this.options) || disabled(options) || moduleLocations()) {
                enabled = false;
                return;
            }
            String release = Target.instance(context).multiReleaseValue();
            version = release == null ? 0 : Integer.parseInt(release.trim());
            String sort = options.get("sortFiles");
            if (sort == null) {
                sort = this.options.get("sortFiles");
            }
            sortForward = sort != null && !sort.equals("reverse");
            sortReverse = "reverse".equals(sort);
            enabled = true;
        } catch (Throwable e) {
            enabled = false;
        }
    }

    private static boolean disabled(Options options) {
        if (options == null) {
            return false;
        }
        if (options.isSet("fileManager.deferClose") || options.isSet("rawDiagnostics")) {
            return true;
        }
        for (Option option : DISABLED_OPTIONS) {
            if (options.isSet(option)) {
                return true;
            }
        }
        return false;
    }

    private boolean moduleLocations() {
        for (StandardLocation location : MODULE_LOCATIONS) {
            if (hasLocation(location)) {
                return true;
            }
        }
        return false;
    }

    @Override
    public ClassLoader getClassLoader(JavaFileManager.Location location) {
        ClassLoader shared = probeLoaders.remove(location);
        if (shared != null) {
            probeLoaders.clear();
            return shared;
        }
        return createClassLoader(location);
    }

    ClassLoader probeClassLoader(JavaFileManager.Location location) {
        ClassLoader existing = probeLoaders.get(location);
        if (existing != null) {
            return existing;
        }
        ClassLoader created = createClassLoader(location);
        if (created != null) {
            probeLoaders.put(location, created);
            ownedLoaders.add(created);
        }
        return created;
    }

    private ClassLoader createClassLoader(JavaFileManager.Location location) {
        if (location == null) {
            throw new NullPointerException();
        }
        if (location.isModuleOrientedLocation()) {
            throw new IllegalArgumentException("location is module-oriented: " + location.getName());
        }
        Iterable<? extends java.io.File> path = getLocation(location);
        if (path == null) {
            return null;
        }
        List<java.net.URL> urls = new ArrayList<>();
        for (java.io.File file : path) {
            try {
                urls.add(file.toURI().toURL());
            } catch (java.net.MalformedURLException e) {
                throw new AssertionError(e);
            }
        }
        if (!entered) {
            ProcessorLoaders.enter();
            entered = true;
        }
        java.net.URL[] array = urls.toArray(new java.net.URL[0]);
        ClassLoader parent = JavacFileManager.class.getClassLoader();
        String classLoaderClass = taskOptions == null ? null : taskOptions.get("procloader");
        if (classLoaderClass == null && options != null) {
            classLoaderClass = options.get("procloader");
        }
        if (classLoaderClass != null) {
            try {
                Class<? extends ClassLoader> type = Class.forName(classLoaderClass, true, parent)
                        .asSubclass(ClassLoader.class);
                return type.getConstructor(java.net.URL[].class, ClassLoader.class)
                        .newInstance(array, parent);
            } catch (ReflectiveOperationException e) {
            }
        }
        boolean shareable = classLoaderClass == null && taskOptions != null && !taskOptions.isSet("accessInternalAPI")
                && (loaderMode == ProcessorLoaders.Mode.ALL || !taskOptions.isSet(Option.PROCESSOR));
        if (shareable && location == StandardLocation.ANNOTATION_PROCESSOR_PATH && lease == null) {
            lease = ProcessorLoaders.acquire(array, parent, loaderMode);
            if (lease != null) {
                return lease.loader();
            }
        }
        shareable &= location == StandardLocation.ANNOTATION_PROCESSOR_PATH || location == StandardLocation.CLASS_PATH;
        ProcessorLoader loader = new ProcessorLoader(array, parent,
                shareable ? loaderMode : ProcessorLoaders.Mode.OFF);
        compilationLoaders.add(loader);
        return loader;
    }

    java.util.function.Consumer<Path> outputs;

    private <T extends FileObject> T track(T file) {
        if (outputs != null && file instanceof PathFileObject path) {
            outputs.accept(path.getPath());
        }
        return file;
    }

    void settle(boolean quiet) {
        directories.settle(quiet);
    }

    void reusable() {
        reusable = true;
    }

    @Override
    public void flush() {
        super.flush();
        if (pathFiles != null) {
            pathFiles.flush();
        }
    }

    @Override
    public void close() throws IOException {
        try {
            if (pathFiles != null) {
                pathFiles.close();
            }
        } finally {
            try {
                super.close();
            } finally {
                for (ClassLoader loader : ownedLoaders) {
                    if (loader instanceof java.io.Closeable closeable) {
                        try {
                            closeable.close();
                        } catch (IOException e) {
                        }
                    }
                }
                ownedLoaders.clear();
                probeLoaders.clear();
                try {
                    for (ProcessorLoader loader : compilationLoaders) {
                        loader.release(reusable);
                    }
                    compilationLoaders.clear();
                    if (lease != null) {
                        ProcessorLoaders.release(lease, reusable);
                        lease = null;
                    }
                } finally {
                    if (entered) {
                        entered = false;
                        ProcessorLoaders.leave();
                    }
                }
            }
        }
    }

    private JavacFileManager pathManager() {
        if (pathFiles == null) {
            JavacFileManager manager = new JavacFileManager(ownContext, false, null);
            if (version > 0) {
                manager.handleOption(Option.MULTIRELEASE, Integer.toString(version));
            }
            pathFiles = manager;
        }
        return pathFiles;
    }

    private static boolean hasArchives(List<Path> paths) {
        for (Path path : paths) {
            try {
                if (Files.isDirectory(path) || !Files.exists(path)) {
                    continue;
                }
                return true;
            } catch (RuntimeException e) {
                return true;
            }
        }
        return false;
    }

    private static boolean samePaths(Collection<? extends Path> paths, List<Path> known) {
        if (known.size() != paths.size()) {
            return false;
        }
        int index = 0;
        for (Path path : paths) {
            if (!known.get(index).equals(path)) {
                return false;
            }
            index++;
        }
        return true;
    }

    private ClasspathIndex.Classpath classpath(StandardLocation location,
            Collection<? extends Path> paths) {
        if (location == StandardLocation.CLASS_PATH) {
            if (!classpathKnown || !samePaths(paths, classpathPaths)) {
                List<Path> list = new ArrayList<>(paths);
                classpathKnown = true;
                classpathPaths = list;
                classpathArchives = hasArchives(list);
                classpath = classpathArchives
                        ? new ClasspathIndex.Classpath(list, List.of(), true, true) : null;
            }
            return classpathArchives ? classpath : null;
        }
        if (!sourcepathKnown || !samePaths(paths, sourcepathPaths)) {
            List<Path> list = new ArrayList<>(paths);
            sourcepathKnown = true;
            sourcepathPaths = list;
            sourcepathArchives = hasArchives(list);
            sourcepath = sourcepathArchives
                    ? new ClasspathIndex.Classpath(List.of(), list, true, true) : null;
        }
        return sourcepathArchives ? sourcepath : null;
    }

    @Override
    public Iterable<JavaFileObject> list(JavaFileManager.Location location, String packageName,
            Set<JavaFileObject.Kind> kinds, boolean recurse) throws IOException {
        if (!enabled || recurse
                || (location != StandardLocation.CLASS_PATH
                        && location != StandardLocation.SOURCE_PATH)) {
            return super.list(location, packageName, kinds, recurse);
        }
        Objects.requireNonNull(packageName);
        Objects.requireNonNull(kinds);
        Collection<? extends Path> paths = getLocationAsPaths(location);
        if (paths == null || paths.size() > ClasspathIndex.MAX_JARS) {
            return super.list(location, packageName, kinds, recurse);
        }
        ClasspathIndex.Classpath snapshot = classpath((StandardLocation) location, paths);
        if (snapshot == null) {
            String relative = packageName.replace('.', '/');
            for (Path path : paths) {
                if (directories.find(path, relative) != DirectoryNames.Presence.ABSENT) {
                    return super.list(location, packageName, kinds, recurse);
                }
            }
            return List.of();
        }
        ClasspathIndex.PackageListing listing =
                ClasspathIndex.listPackage(session, snapshot, packageName, version, kinds);
        if (listing.fallback) {
            return super.list(location, packageName, kinds, recurse);
        }
        List<JavaFileObject> out = new ArrayList<>();
        for (ClasspathIndex.Segment segment : listing.segments) {
            if (segment.directory != null) {
                listDirectory(segment.directory, packageName, kinds, out);
            } else {
                for (ClasspathIndex.Entry entry : segment.entries) {
                    out.add(new ListedFileObject(entry));
                }
            }
        }
        return out;
    }

    private Path canonicalPath(Path path) {
        Path cached = canonicalRoots.get(path);
        if (cached != null) {
            return cached;
        }
        Path resolved;
        try {
            resolved = Host.realPath(path);
        } catch (IOException e) {
            resolved = path.toAbsolutePath().normalize();
        }
        canonicalRoots.put(path, resolved);
        return resolved;
    }

    private static boolean caseMapCheck(Path path, String name) {
        if (java.io.File.separatorChar == '/') {
            return true;
        }
        String real;
        char separator;
        try {
            real = Host.realPath(path, LinkOption.NOFOLLOW_LINKS).toString();
            separator = path.getFileSystem().getSeparator().charAt(0);
        } catch (IOException e) {
            return false;
        }
        char[] pathChars = real.toCharArray();
        char[] nameChars = name.toCharArray();
        int i = pathChars.length - 1;
        int j = nameChars.length - 1;
        while (i >= 0 && j >= 0) {
            while (i >= 0 && pathChars[i] == separator) {
                i--;
            }
            while (j >= 0 && nameChars[j] == '/') {
                j--;
            }
            if (i >= 0 && j >= 0) {
                if (pathChars[i] != nameChars[j]) {
                    return false;
                }
                i--;
                j--;
            }
        }
        return j < 0;
    }

    private static List<Path> files(Path directory) throws IOException {
        List<Path> files = new ArrayList<>();
        try (DirectoryStream<Path> stream = Files.newDirectoryStream(directory)) {
            for (Path file : stream) {
                files.add(file);
            }
        }
        return files;
    }

    private static List<Path> files(Path directory, Set<Path> regular) throws IOException {
        List<Path> files = new ArrayList<>();
        Files.walkFileTree(directory, EnumSet.of(FileVisitOption.FOLLOW_LINKS), 1, new SimpleFileVisitor<>() {
            @Override
            public FileVisitResult visitFile(Path file, BasicFileAttributes attributes) {
                if (file != directory) {
                    files.add(file);
                    if (attributes.isRegularFile()) {
                        regular.add(file);
                    }
                }
                return FileVisitResult.CONTINUE;
            }

            @Override
            public FileVisitResult visitFileFailed(Path file, IOException e) throws IOException {
                if (file == directory) {
                    throw e;
                }
                files.add(file);
                return FileVisitResult.CONTINUE;
            }
        });
        return files;
    }

    private void listDirectory(Path root, String packageName, Set<JavaFileObject.Kind> kinds,
            List<JavaFileObject> out) throws IOException {
        String relative = packageName.isEmpty() ? "" : packageName.replace('.', '/');
        DirectoryNames.Presence presence = directories.find(root, relative);
        if (presence == DirectoryNames.Presence.ABSENT) {
            return;
        }
        Path directory;
        try {
            directory = relative.isEmpty() ? root : root.resolve(relative);
        } catch (InvalidPathException e) {
            return;
        }
        if (presence == DirectoryNames.Presence.UNKNOWN
                && (!Files.exists(directory) || !caseMapCheck(directory, relative))) {
            return;
        }
        List<Path> files;
        Set<Path> regular = Collections.newSetFromMap(new IdentityHashMap<>());
        try {
            files = LISTED_ATTRIBUTES ? files(directory, regular) : files(directory);
        } catch (IOException | RuntimeException e) {
            return;
        }
        if (sortForward) {
            files.sort(Comparator.comparing(path -> path.getFileName()));
        } else if (sortReverse) {
            files.sort((first, second) -> second.getFileName().compareTo(first.getFileName()));
        }
        Path canonicalRoot = canonicalPath(root);
        for (Path file : files) {
            String name = file.getFileName().toString();
            if (name.endsWith("/")) {
                name = name.substring(0, name.length() - 1);
            }
            if (!kinds.contains(kindOf(name)) || !regular.contains(file) && Files.isDirectory(file)) {
                continue;
            }
            String relativeFile = relative.isEmpty() ? name : relative + "/" + name;
            try {
                Path canonicalFile = canonicalRoot.resolve(relativeFile);
                Path userFile = root.resolve(relativeFile);
                out.add(new DirectoryFileObject(canonicalFile, root, userFile, relativeFile,
                        name));
            } catch (InvalidPathException e) {
                throw new IOException("error accessing directory " + root + e);
            }
        }
    }

    private static JavaFileObject.Kind kindOf(String name) {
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

    @Override
    public String inferBinaryName(JavaFileManager.Location location, JavaFileObject file) {
        if (file instanceof ListedFileObject || file instanceof DirectoryFileObject) {
            Objects.requireNonNull(location);
            if (location.isModuleOrientedLocation()) {
                throw new IllegalArgumentException("location is module-oriented: " + location.getName());
            }
            Collection<? extends Path> paths = getLocationAsPaths(location);
            if (paths == null) {
                return null;
            }
            if (file instanceof ListedFileObject listed) {
                return listed.qualifiedName();
            }
            return ((DirectoryFileObject) file).binaryName;
        }
        return super.inferBinaryName(location, file);
    }

    @Override
    public FileObject getFileForOutput(JavaFileManager.Location location, String packageName, String relativeName,
            FileObject sibling) throws IOException {
        directories.changed();
        return track(super.getFileForOutput(location, packageName, relativeName, sibling));
    }

    @Override
    public boolean isSameFile(FileObject a, FileObject b) {
        if (a instanceof ListedFileObject listed && b instanceof PathFileObject file) {
            return listed.sameFile(file);
        }
        if (a instanceof PathFileObject file && b instanceof ListedFileObject listed) {
            return listed.sameFile(file);
        }
        if (a instanceof DirectoryFileObject first && b instanceof PathFileObject file) {
            return first.path().equals(file.getPath());
        }
        if (a instanceof PathFileObject file && b instanceof DirectoryFileObject second) {
            return second.path().equals(file.getPath());
        }
        if (a instanceof DirectoryFileObject first && b instanceof DirectoryFileObject second) {
            return first.path().equals(second.path());
        }
        return super.isSameFile(a, b);
    }

    @Override
    public FileObject getFileForInput(JavaFileManager.Location location, String packageName,
            String relativeName) throws IOException {
        Objects.requireNonNull(location);
        if (location.isModuleOrientedLocation()) {
            throw new IllegalArgumentException("location is module-oriented: " + location.getName());
        }
        Objects.requireNonNull(packageName);
        if (!isRelativeUri(relativeName)) {
            throw new IllegalArgumentException("Invalid relative name: " + relativeName);
        }
        if (enabled && (location == StandardLocation.CLASS_PATH
                || location == StandardLocation.SOURCE_PATH)) {
            Collection<? extends Path> paths = getLocationAsPaths(location);
            if (paths != null && paths.size() <= ClasspathIndex.MAX_JARS) {
                StandardLocation standard = (StandardLocation) location;
                ClasspathIndex.Classpath snapshot = classpath(standard, paths);
                if (snapshot != null) {
                    ClasspathIndex.FileLookup lookup = ClasspathIndex.file(session, snapshot,
                            packageName, relativeName, version);
                    if (lookup.entry != null) {
                        return new ListedFileObject(lookup.entry);
                    }
                    if (!lookup.fallback && !lookup.directory) {
                        return null;
                    }
                }
            }
        }
        return super.getFileForInput(location, packageName, relativeName);
    }

    @Override
    public JavaFileObject getJavaFileForInput(JavaFileManager.Location location, String className,
            JavaFileObject.Kind kind) throws IOException {
        Objects.requireNonNull(location);
        if (location.isModuleOrientedLocation()) {
            throw new IllegalArgumentException("location is module-oriented: " + location.getName());
        }
        Objects.requireNonNull(className);
        Objects.requireNonNull(kind);
        if (kind != JavaFileObject.Kind.SOURCE && kind != JavaFileObject.Kind.CLASS) {
            throw new IllegalArgumentException("Invalid kind: " + kind);
        }
        if (className.startsWith(".")) {
            return super.getJavaFileForInput(location, className, kind);
        }
        int dot = className.lastIndexOf('.');
        String packageName = dot < 0 ? "" : className.substring(0, dot);
        String simpleName = dot < 0 ? className : className.substring(dot + 1);
        return (JavaFileObject) getFileForInput(location, packageName,
                simpleName + kind.extension);
    }

    @Override
    public Path asPath(FileObject file) {
        if (file instanceof ListedFileObject listed) {
            return listed.path();
        }
        if (file instanceof DirectoryFileObject directory) {
            return directory.path();
        }
        return super.asPath(file);
    }

    private PathFileObject listedFile(ListedFileObject listed) {
        String virtual = listed.virtualPath();
        int slash = virtual.lastIndexOf('/');
        String packageName = slash < 0 ? "" : virtual.substring(0, slash).replace('/', '.');
        String relativeName = slash < 0 ? virtual : virtual.substring(slash + 1);
        try {
            JavacFileManager manager = pathManager();
            manager.setLocationFromPaths(StandardLocation.CLASS_PATH,
                    List.of(listed.jarPath()));
            FileObject file = null;
            try {
                file = manager.getFileForInput(StandardLocation.CLASS_PATH, packageName,
                        relativeName);
            } catch (IOException | RuntimeException e) {
            }
            if (file instanceof PathFileObject pathFile) {
                return pathFile;
            }
            for (JavaFileObject candidate : manager.list(StandardLocation.CLASS_PATH,
                    packageName, EnumSet.allOf(JavaFileObject.Kind.class), false)) {
                if (candidate instanceof PathFileObject pathFile
                        && pathFile.getPath().toString().equals("/" + virtual)) {
                    return pathFile;
                }
            }
        } catch (IOException | RuntimeException e) {
        }
        return null;
    }

    private final class DirectoryFileObject implements JavaFileObject {
        private final Path path;
        private final Path userRoot;
        private final Path userPath;
        private final String relativePath;
        private final String shortName;
        private final String binaryName;
        private final JavaFileObject.Kind kind;

        DirectoryFileObject(Path path, Path userRoot, Path userPath, String relativePath,
                String name) {
            this.path = path;
            this.userRoot = userRoot;
            this.userPath = userPath;
            this.relativePath = relativePath;
            this.shortName = name;
            int dot = relativePath.lastIndexOf('.');
            String base = dot < 0 ? relativePath : relativePath.substring(0, dot);
            this.binaryName = base.replace('/', '.');
            this.kind = kindOf(name);
        }

        Path path() {
            return path;
        }

        @Override
        public URI toUri() {
            return path.toUri();
        }

        @Override
        public String getName() {
            return userPath.toString();
        }

        public String getShortName() {
            return shortName;
        }

        private JavaFileObject output() {
            return CachingJavacFileManager.super.getJavaFileObjects(path).iterator().next();
        }

        @Override
        public InputStream openInputStream() throws IOException {
            return Files.newInputStream(path);
        }

        @Override
        public OutputStream openOutputStream() throws IOException {
            CachingJavacFileManager.this.flushCache(this);
            return output().openOutputStream();
        }

        @Override
        public Reader openReader(boolean ignoreEncodingErrors) throws IOException {
            return new InputStreamReader(openInputStream(),
                    CachingJavacFileManager.this.getDecoder(
                            CachingJavacFileManager.this.getEncodingName(), ignoreEncodingErrors));
        }

        @Override
        public CharSequence getCharContent(boolean ignoreEncodingErrors) throws IOException {
            CharBuffer cached = CachingJavacFileManager.this.getCachedContent(this);
            if (cached != null) {
                return cached;
            }
            try (InputStream in = openInputStream()) {
                ByteBuffer buffer = CachingJavacFileManager.this.makeByteBuffer(in);
                JavaFileObject previous = CachingJavacFileManager.this.log.useSource(this);
                try {
                    cached = CachingJavacFileManager.this.decode(buffer, ignoreEncodingErrors);
                } finally {
                    CachingJavacFileManager.this.log.useSource(previous);
                }
                CachingJavacFileManager.this.recycleByteBuffer(buffer);
                if (!ignoreEncodingErrors) {
                    CachingJavacFileManager.this.cache(this, cached);
                }
            }
            return cached;
        }

        @Override
        public Writer openWriter() throws IOException {
            CachingJavacFileManager.this.flushCache(this);
            return output().openWriter();
        }

        @Override
        public long getLastModified() {
            try {
                return Files.getLastModifiedTime(path).toMillis();
            } catch (IOException e) {
                return 0;
            }
        }

        @Override
        public boolean delete() {
            try {
                Files.delete(path);
                return true;
            } catch (IOException e) {
                return false;
            }
        }

        @Override
        public JavaFileObject.Kind getKind() {
            return kind;
        }

        @Override
        public boolean isNameCompatible(String simpleName, JavaFileObject.Kind requested) {
            Objects.requireNonNull(simpleName);
            Objects.requireNonNull(requested);
            if (requested == JavaFileObject.Kind.OTHER && kind != JavaFileObject.Kind.OTHER) {
                return false;
            }
            String expected = simpleName + requested.extension;
            String name = path.getFileName().toString();
            if (name.equals(expected)) {
                return true;
            }
            if (path.getFileSystem() == java.nio.file.FileSystems.getDefault()) {
                if (System.getProperty("os.name", "").contains("OS X")
                        && java.text.Normalizer.isNormalized(name, java.text.Normalizer.Form.NFD)
                        && java.text.Normalizer.isNormalized(expected,
                                java.text.Normalizer.Form.NFC)) {
                    String normalized = java.text.Normalizer.normalize(name,
                            java.text.Normalizer.Form.NFC);
                    if (normalized.equals(expected)) {
                        return true;
                    }
                }
                if (name.equalsIgnoreCase(expected)) {
                    try {
                        return Host.realPath(path, LinkOption.NOFOLLOW_LINKS).getFileName()
                                .toString().equals(expected);
                    } catch (IOException e) {
                    }
                }
            }
            return false;
        }

        @Override
        public NestingKind getNestingKind() {
            return null;
        }

        @Override
        public Modifier getAccessLevel() {
            return null;
        }

        @Override
        public boolean equals(Object other) {
            if (other instanceof DirectoryFileObject directory) {
                return path.equals(directory.path);
            }
            if (other instanceof PathFileObject file) {
                return path.equals(file.getPath());
            }
            return false;
        }

        @Override
        public int hashCode() {
            return path.hashCode();
        }

        @Override
        public String toString() {
            return "DirectoryFileObject[" + userRoot + ":" + relativePath + "]";
        }
    }

    private final class ListedFileObject implements JavaFileObject {
        private final ClasspathIndex.Entry entry;
        private final JavaFileObject.Kind kind;
        private String shortName;
        private Path path;

        ListedFileObject(ClasspathIndex.Entry entry) {
            this.entry = entry;
            this.kind = kindOf(entry.virtualPath());
        }

        String qualifiedName() {
            return entry.qualifiedName;
        }

        String virtualPath() {
            return entry.virtualPath();
        }

        Path jarPath() {
            return entry.userJarPath();
        }

        Path path() {
            if (path == null) {
                PathFileObject file = listedFile(this);
                if (file != null) {
                    path = file.getPath();
                }
            }
            if (path == null) {
                throw new IllegalArgumentException(getName());
            }
            return path;
        }

        boolean sameFile(PathFileObject other) {
            try {
                return path().equals(other.getPath());
            } catch (RuntimeException e) {
                return false;
            }
        }

        @Override
        public URI toUri() {
            return entry.uri();
        }

        @Override
        public String getName() {
            return entry.jarName() + "(" + "/" + entry.virtualPath() + ")";
        }

        String getShortName() {
            return shortName();
        }

        private String shortName() {
            String name = shortName;
            if (name != null) {
                return name;
            }
            String path = entry.virtualPath();
            int slash = path.lastIndexOf('/');
            name = slash < 0 ? path : path.substring(slash + 1);
            shortName = name;
            return name;
        }

        @Override
        public InputStream openInputStream() throws IOException {
            return entry.openStream();
        }

        @Override
        public OutputStream openOutputStream() {
            throw new java.nio.file.ReadOnlyFileSystemException();
        }

        @Override
        public Reader openReader(boolean ignoreEncodingErrors) throws IOException {
            return new InputStreamReader(openInputStream(),
                    CachingJavacFileManager.this.getDecoder(
                            CachingJavacFileManager.this.getEncodingName(), ignoreEncodingErrors));
        }

        @Override
        public CharSequence getCharContent(boolean ignoreEncodingErrors) throws IOException {
            CharBuffer cached = CachingJavacFileManager.this.getCachedContent(this);
            if (cached != null) {
                return cached;
            }
            try (InputStream in = openInputStream()) {
                ByteBuffer buffer = CachingJavacFileManager.this.makeByteBuffer(in);
                JavaFileObject previous = CachingJavacFileManager.this.log.useSource(this);
                try {
                    cached = CachingJavacFileManager.this.decode(buffer, ignoreEncodingErrors);
                } finally {
                    CachingJavacFileManager.this.log.useSource(previous);
                }
                CachingJavacFileManager.this.recycleByteBuffer(buffer);
                if (!ignoreEncodingErrors) {
                    CachingJavacFileManager.this.cache(this, cached);
                }
            }
            return cached;
        }

        @Override
        public Writer openWriter() {
            throw new java.nio.file.ReadOnlyFileSystemException();
        }

        @Override
        public long getLastModified() {
            return entry.entryModified();
        }

        @Override
        public boolean delete() {
            throw new java.nio.file.ReadOnlyFileSystemException();
        }

        @Override
        public JavaFileObject.Kind getKind() {
            return kind;
        }

        @Override
        public boolean isNameCompatible(String simpleName, JavaFileObject.Kind requested) {
            Objects.requireNonNull(simpleName);
            Objects.requireNonNull(requested);
            if (requested == JavaFileObject.Kind.OTHER && kind != JavaFileObject.Kind.OTHER) {
                return false;
            }
            return shortName().equals(simpleName + requested.extension);
        }

        @Override
        public NestingKind getNestingKind() {
            return null;
        }

        @Override
        public Modifier getAccessLevel() {
            return null;
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof ListedFileObject listed
                    && CachingJavacFileManager.this == listed.outer()
                    && Objects.equals(entry.jarRealPath(), listed.entry.jarRealPath())
                    && Objects.equals(entry.virtualPath(), listed.entry.virtualPath());
        }

        @Override
        public int hashCode() {
            return Arrays.hashCode(("/" + entry.virtualPath()).getBytes(StandardCharsets.UTF_8));
        }

        CachingJavacFileManager outer() {
            return CachingJavacFileManager.this;
        }

        @Override
        public String toString() {
            return "JarFileObject[" + entry.jarName() + ":" + "/" + entry.virtualPath() + "]";
        }
    }
}
