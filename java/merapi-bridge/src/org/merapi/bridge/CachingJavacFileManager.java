package org.merapi.bridge;

import com.sun.tools.javac.api.ClientCodeWrapper;
import com.sun.tools.javac.file.CacheFSInfo;
import com.sun.tools.javac.file.JavacFileManager;
import com.sun.tools.javac.jvm.Target;
import com.sun.tools.javac.main.Option;
import com.sun.tools.javac.util.Context;
import com.sun.tools.javac.util.Log;
import com.sun.tools.javac.util.Options;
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
import java.nio.file.Files;
import java.nio.file.InvalidPathException;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.stream.Stream;
import javax.lang.model.element.Modifier;
import javax.lang.model.element.NestingKind;
import javax.tools.DiagnosticListener;
import javax.tools.JavaFileManager;
import javax.tools.JavaFileObject;
import javax.tools.StandardJavaFileManager;
import javax.tools.StandardLocation;

@ClientCodeWrapper.Trusted
final class CachingJavacFileManager extends JavacFileManager {
    private final ClasspathIndex.Session session = new ClasspathIndex.Session();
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
    private final Map<JavaFileManager.Location, ClassLoader> loaders = new HashMap<>();
    private final List<ClassLoader> created = new ArrayList<>();

    private CachingJavacFileManager(Context context, boolean register, Charset charset) {
        super(context, register, charset);
    }

    static StandardJavaFileManager create(DiagnosticListener<? super JavaFileObject> listener) {
        Context context = new Context();
        context.put(Locale.class, (Locale) null);
        if (listener != null) {
            context.put(DiagnosticListener.class, listener);
        }
        context.put(Log.errKey, new PrintWriter(System.err, true));
        CacheFSInfo.preRegister(context);
        return new CachingJavacFileManager(context, true, null);
    }

    void configure(Context context) {
        try {
            Options options = Options.instance(context);
            if (disabled(options) || moduleLocations()) {
                enabled = false;
                return;
            }
            String release = Target.instance(context).multiReleaseValue();
            version = release == null ? 0 : Integer.parseInt(release.trim());
            String sort = options.get("sortFiles");
            sortForward = sort != null && !sort.equals("reverse");
            sortReverse = "reverse".equals(sort);
            enabled = true;
        } catch (Throwable e) {
            enabled = false;
        }
    }

    private static boolean disabled(Options options) {
        Option[] names = {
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
        for (Option option : names) {
            if (options.isSet(option)) {
                return true;
            }
        }
        return false;
    }

    private boolean moduleLocations() {
        StandardLocation[] locations = {
            StandardLocation.MODULE_PATH,
            StandardLocation.UPGRADE_MODULE_PATH,
            StandardLocation.PATCH_MODULE_PATH,
            StandardLocation.MODULE_SOURCE_PATH,
            StandardLocation.ANNOTATION_PROCESSOR_MODULE_PATH,
        };
        for (StandardLocation location : locations) {
            if (hasLocation(location)) {
                return true;
            }
        }
        return false;
    }

    @Override
    public ClassLoader getClassLoader(JavaFileManager.Location location) {
        ClassLoader cached = loaders.get(location);
        if (cached != null) {
            return cached;
        }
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
        URLClassLoader loaded = new URLClassLoader(urls.toArray(new java.net.URL[0]),
                JavacFileManager.class.getClassLoader());
        loaders.put(location, loaded);
        created.add(loaded);
        return loaded;
    }

    @Override
    public boolean handleOption(Option option, String value) {
        boolean accepted = super.handleOption(option, value);
        loaders.clear();
        return accepted;
    }

    @Override
    public void setLocation(JavaFileManager.Location location, Iterable<? extends java.io.File> files)
            throws IOException {
        super.setLocation(location, files);
        loaders.remove(location);
    }

    @Override
    public void setLocationFromPaths(JavaFileManager.Location location,
            Collection<? extends Path> paths) throws IOException {
        super.setLocationFromPaths(location, paths);
        loaders.remove(location);
    }

    @Override
    public void close() throws IOException {
        try {
            super.close();
        } finally {
            for (ClassLoader loader : created) {
                if (loader instanceof java.io.Closeable closeable) {
                    try {
                        closeable.close();
                    } catch (IOException e) {
                    }
                }
            }
            created.clear();
            loaders.clear();
        }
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

    private ClasspathIndex.Classpath classpath(StandardLocation location,
            Collection<? extends Path> paths) {
        List<Path> list = new ArrayList<>(paths);
        if (location == StandardLocation.CLASS_PATH) {
            if (!classpathKnown || !list.equals(classpathPaths)) {
                classpathKnown = true;
                classpathPaths = list;
                classpathArchives = hasArchives(list);
                classpath = classpathArchives
                        ? new ClasspathIndex.Classpath(list, List.of(), true) : null;
            }
            return classpathArchives ? classpath : null;
        }
        if (!sourcepathKnown || !list.equals(sourcepathPaths)) {
            sourcepathKnown = true;
            sourcepathPaths = list;
            sourcepathArchives = hasArchives(list);
            sourcepath = sourcepathArchives
                    ? new ClasspathIndex.Classpath(List.of(), list, true) : null;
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
        Collection<? extends Path> paths = getLocationAsPaths(location);
        if (paths == null || paths.size() > ClasspathIndex.MAX_JARS) {
            return super.list(location, packageName, kinds, recurse);
        }
        ClasspathIndex.Classpath snapshot = classpath((StandardLocation) location, paths);
        if (snapshot == null) {
            return super.list(location, packageName, kinds, recurse);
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

    private void listDirectory(Path root, String packageName, Set<JavaFileObject.Kind> kinds,
            List<JavaFileObject> out) throws IOException {
        String relative = packageName.isEmpty() ? "" : packageName.replace('.', '/');
        Path directory;
        try {
            directory = relative.isEmpty() ? root : root.resolve(relative);
        } catch (InvalidPathException e) {
            return;
        }
        if (!Files.exists(directory) || !caseMapCheck(directory, relative)) {
            return;
        }
        List<Path> files;
        try (Stream<Path> stream = Files.list(directory)) {
            files = stream.toList();
        } catch (IOException | RuntimeException e) {
            return;
        }
        if (sortForward) {
            files.sort(Comparator.comparing(path -> path.getFileName().toString()));
        } else if (sortReverse) {
            files.sort((a, b) -> b.getFileName().toString().compareTo(a.getFileName().toString()));
        }
        for (Path file : files) {
            String name = file.getFileName().toString();
            if (name.endsWith("/")) {
                name = name.substring(0, name.length() - 1);
            }
            if (Files.isDirectory(file) || !kinds.contains(kindOf(name))) {
                continue;
            }
            try {
                out.add(getJavaFileObjects(file).iterator().next());
            } catch (InvalidPathException e) {
                throw new IOException("error accessing directory " + root + e);
            }
        }
    }

    private static boolean caseMapCheck(Path path, String name) {
        if (java.io.File.separatorChar == '/') {
            return true;
        }
        String real;
        char separator;
        try {
            real = path.toRealPath(LinkOption.NOFOLLOW_LINKS).toString();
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
        if (file instanceof ListedFileObject listed) {
            return listed.qualifiedName();
        }
        return super.inferBinaryName(location, file);
    }

    @Override
    public boolean isSameFile(javax.tools.FileObject a, javax.tools.FileObject b) {
        if (a instanceof ListedFileObject || b instanceof ListedFileObject) {
            return a instanceof ListedFileObject first && b instanceof ListedFileObject second
                    && first.equals(second);
        }
        return super.isSameFile(a, b);
    }

    @Override
    public boolean contains(JavaFileManager.Location location, javax.tools.FileObject file)
            throws IOException {
        if (file instanceof ListedFileObject) {
            return false;
        }
        return super.contains(location, file);
    }

    private final class ListedFileObject implements JavaFileObject {
        private final ClasspathIndex.Entry entry;
        private final JavaFileObject.Kind kind;
        private final String binaryName;
        private final String shortName;

        ListedFileObject(ClasspathIndex.Entry entry) {
            this.entry = entry;
            String path = entry.virtualPath();
            int slash = path.lastIndexOf('/');
            String name = slash < 0 ? path : path.substring(slash + 1);
            this.kind = kindOf(name);
            this.shortName = name;
            int dot = path.lastIndexOf('.');
            String base = dot < 0 ? path : path.substring(0, dot);
            this.binaryName = base.replace('/', '.');
        }

        String qualifiedName() {
            return binaryName;
        }

        @Override
        public URI toUri() {
            return entry.uri;
        }

        @Override
        public String getName() {
            return entry.jarName() + "(" + "/" + entry.virtualPath() + ")";
        }

        String getShortName() {
            return shortName;
        }

        @Override
        public InputStream openInputStream() throws IOException {
            return entry.openStream();
        }

        @Override
        public OutputStream openOutputStream() {
            throw new UnsupportedOperationException();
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
            throw new UnsupportedOperationException();
        }

        @Override
        public long getLastModified() {
            return entry.entryModified();
        }

        @Override
        public boolean delete() {
            return false;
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
            return shortName.equals(simpleName + requested.extension);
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
            return Objects.hash(System.identityHashCode(CachingJavacFileManager.this),
                    entry.jarRealPath(), entry.virtualPath());
        }

        CachingJavacFileManager outer() {
            return CachingJavacFileManager.this;
        }

        @Override
        public String toString() {
            return "JarFileObject[" + "/" + entry.virtualPath() + "]";
        }
    }
}
