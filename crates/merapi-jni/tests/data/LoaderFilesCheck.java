import java.io.IOException;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.nio.file.StandardOpenOption;
import java.nio.file.attribute.FileTime;
import java.util.List;
import java.util.Locale;
import java.util.Properties;
import java.util.ServiceLoader;
import java.util.Set;
import java.util.concurrent.CyclicBarrier;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.zip.CRC32;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;
import javax.tools.DiagnosticCollector;
import javax.tools.JavaCompiler;
import javax.tools.JavaFileObject;
import javax.tools.StandardJavaFileManager;

public class LoaderFilesCheck {
    private static final FileTime TIME = FileTime.fromMillis(1_700_000_000_000L);
    private static final AtomicInteger RUNS = new AtomicInteger();
    private static JavaCompiler compiler;
    private static Path root;
    private static Path classes;

    static void put(ZipOutputStream out, String name, byte[] bytes) throws IOException {
        ZipEntry entry = new ZipEntry(name);
        entry.setMethod(ZipEntry.STORED);
        entry.setSize(bytes.length);
        CRC32 crc = new CRC32();
        crc.update(bytes);
        entry.setCrc(crc.getValue());
        entry.setTime(0);
        out.putNextEntry(entry);
        out.write(bytes);
    }

    static Path jar(Path jar, String version) throws IOException {
        try (ZipOutputStream out = new ZipOutputStream(Files.newOutputStream(jar))) {
            put(out, "META-INF/services/javax.annotation.processing.Processor", "q.Probe".getBytes());
            put(out, "q/Probe.class", Files.readAllBytes(classes.resolve("q/Probe.class")));
            put(out, "q/Late.class", Files.readAllBytes(classes.resolve("q/Late.class")));
            put(out, "q/version.txt", version.getBytes());
        }
        Files.setLastModifiedTime(jar, TIME);
        return jar;
    }

    static String run(String path, String... extra) throws Exception {
        int id = RUNS.incrementAndGet();
        Path source = root.resolve("src" + id).resolve("A.java");
        Files.createDirectories(source.getParent());
        Files.writeString(source, "class A {}\n");
        DiagnosticCollector<JavaFileObject> diagnostics = new DiagnosticCollector<>();
        List<String> options = new java.util.ArrayList<>(List.of("-d", source.getParent().toString(), "-cp", path,
                "-processorpath", path));
        options.addAll(List.of(extra));
        try (StandardJavaFileManager files = compiler.getStandardFileManager(diagnostics, null, null)) {
            boolean success = compiler.getTask(null, files, diagnostics, options, null,
                    files.getJavaFileObjects(source)).call();
            if (!success || !Files.isRegularFile(source.resolveSibling("A.class"))) {
                throw new AssertionError("failed: " + diagnostics.getDiagnostics());
            }
        }
        for (var diagnostic : diagnostics.getDiagnostics()) {
            String message = diagnostic.getMessage(Locale.ROOT);
            if (message.startsWith("probe ")) {
                return message.substring(6);
            }
        }
        throw new AssertionError("no processor: " + diagnostics.getDiagnostics());
    }

    static void expect(String label, String expected, String actual) {
        if (!expected.equals(actual)) {
            throw new AssertionError(label + ": expected " + expected + " but got " + actual);
        }
        System.out.println(label + ": " + actual);
    }

    static void closed(String label) throws IOException {
        Path descriptors = Path.of("/proc/self/fd");
        if (!Files.isDirectory(descriptors)) {
            return;
        }
        String name = root.toRealPath().toString();
        try (DirectoryStream<Path> stream = Files.newDirectoryStream(descriptors)) {
            for (Path descriptor : stream) {
                String target;
                try {
                    target = Files.readSymbolicLink(descriptor).toString();
                } catch (IOException e) {
                    continue;
                }
                if (target.contains(name) && target.contains(".jar")) {
                    throw new AssertionError(label + ": " + target + " is open");
                }
            }
        }
        for (String line : Files.readAllLines(Path.of("/proc/self/maps"))) {
            if (line.contains(name) && line.contains(".jar")) {
                throw new AssertionError(label + ": mapped " + line);
            }
        }
    }

    private static final class Swap extends Properties {
        private final transient Path from;
        private final transient Path to;

        Swap(Properties properties, Path from, Path to) {
            putAll(properties);
            this.from = from;
            this.to = to;
        }

        @Override
        public Set<String> stringPropertyNames() {
            boolean loaders = StackWalker.getInstance().walk(frames -> frames
                    .anyMatch(frame -> frame.getClassName().endsWith(".ProcessorLoaders")));
            if (loaders && Files.exists(from)) {
                try {
                    Files.move(from, to, StandardCopyOption.REPLACE_EXISTING);
                } catch (IOException e) {
                    throw new java.io.UncheckedIOException(e);
                }
            }
            return super.stringPropertyNames();
        }
    }

    public static void main(String[] args) throws Exception {
        root = Path.of(args[0]);
        classes = Path.of(args[1]);
        boolean reused = Boolean.parseBoolean(args[2]);
        String again = reused ? "2" : "1";
        for (JavaCompiler candidate : ServiceLoader.load(JavaCompiler.class)) {
            if (candidate.name().equals("merapi")) {
                compiler = candidate;
            }
        }
        Path directory = Files.createDirectories(root.resolve("jars with space"));
        Path jar = jar(directory.resolve("probe.jar"), "one");
        expect("first", "one 1 null", run(jar.toString()));
        closed("first");
        expect("reused", "one " + again + " null", run(jar.toString(), "-Alate=x"));
        closed("reused");

        long size = Files.size(jar);
        Path copy = Files.copy(jar, directory.resolve("copy.jar"), StandardCopyOption.COPY_ATTRIBUTES);
        Files.delete(jar);
        Files.move(copy, jar);
        expect("same content", "one 1 null", run(jar.toString()));
        expect("same content again", "one " + again + " null", run(jar.toString()));

        jar(directory.resolve("next.jar"), "two");
        Files.move(directory.resolve("next.jar"), jar, StandardCopyOption.REPLACE_EXISTING);
        expect("moved over", "two 1 null", run(jar.toString()));
        expect("moved over again", "two " + again + " null", run(jar.toString()));

        byte[] bytes = Files.readAllBytes(jar(directory.resolve("bytes.jar"), "six"));
        Files.write(jar, bytes, StandardOpenOption.WRITE, StandardOpenOption.TRUNCATE_EXISTING);
        Files.setLastModifiedTime(jar, TIME);
        if (Files.size(jar) != size || !Files.getLastModifiedTime(jar).equals(TIME)) {
            throw new AssertionError("size or time changed");
        }
        expect("written over", "six 1 null", run(jar.toString()));
        expect("written over again", "six " + again + " null", run(jar.toString()));

        System.getProperties().put("probe.barrier", new CyclicBarrier(2));
        ExecutorService executor = Executors.newFixedThreadPool(2);
        try {
            Future<String> left = executor.submit(() -> run(jar.toString(), "-Await=x"));
            Future<String> right = executor.submit(() -> run(jar.toString(), "-Await=x"));
            List<String> both = new java.util.ArrayList<>(List.of(left.get(), right.get()));
            both.sort(null);
            expect("simultaneous", "[six 1 null, six " + (reused ? "3" : "1") + " null]", both.toString());
        } finally {
            executor.shutdown();
            System.getProperties().remove("probe.barrier");
        }
        closed("simultaneous");

        if (reused) {
            CyclicBarrier barrier = new CyclicBarrier(2);
            System.getProperties().put("probe.barrier", barrier);
            ExecutorService holder = Executors.newSingleThreadExecutor();
            try {
                String refused = jar + java.io.File.pathSeparator + classes;
                Future<String> held = holder.submit(() -> run(refused, "-Ahold=x"));
                barrier.await();
                String other = run(jar.toString());
                barrier.await();
                expect("beside a loader that is not reused", "six 1 null", held.get());
                System.out.println("beside: " + other);
            } finally {
                holder.shutdown();
                System.getProperties().remove("probe.barrier");
            }
            closed("beside");
        }

        Path after = jar(directory.resolve("after.jar"), "aft");
        expect("before a late class", "aft 1 null", run(after.toString(), "-Aafter=x"));
        try {
            ((Runnable) System.getProperties().remove("probe.after")).run();
            throw new AssertionError("a class was loaded from a closed jar");
        } catch (NoClassDefFoundError e) {
            System.out.println("late class: " + e.getMessage());
        }
        expect("after a late class", "aft 1 null", run(after.toString(), "-Alate=x"));
        expect("after a late class again", "aft " + again + " null", run(after.toString(), "-Alate=x"));

        Path swapped = jar(directory.resolve("swapped.jar"), "old");
        expect("before a swap", "old 1 null", run(swapped.toString()));
        Path fresh = jar(directory.resolve("fresh.jar"), "new");
        Properties properties = System.getProperties();
        System.setProperties(new Swap(properties, fresh, swapped));
        try {
            expect("swapped before opening", (reused ? "new" : "old") + " 1 null", run(swapped.toString()));
        } finally {
            System.setProperties(properties);
        }
        if (Files.exists(fresh) == reused) {
            throw new AssertionError("swap: " + reused);
        }
        closed("swapped");

        if (java.io.File.separatorChar == '\\') {
            String upper = jar.toString().toUpperCase(Locale.ROOT);
            String third = run(jar.toString());
            String fourth = run(upper);
            if (reused && (third.startsWith("six 1 ") || fourth.startsWith("six 1 "))) {
                throw new AssertionError("case: " + third + ", " + fourth);
            }
            System.out.println("case: " + third + ", " + fourth);
        }

        StringBuilder name = new StringBuilder();
        while (name.length() < 120) {
            name.append("long-directory-");
        }
        Path deep = Files.createDirectories(directory.resolve(name.toString()).resolve(name.toString()));
        Path distant = jar(deep.resolve("probe.jar"), "far");
        expect("long path", "far 1 null", run(distant.toString()));
        expect("long path again", "far " + again + " null", run(distant.toString()));

        try (var paths = Files.walk(directory)) {
            for (Path path : paths.sorted(java.util.Comparator.reverseOrder()).toList()) {
                Files.delete(path);
            }
        }
        System.out.println("done");
    }
}
