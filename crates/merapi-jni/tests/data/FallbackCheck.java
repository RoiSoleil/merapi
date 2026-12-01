import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.ServiceLoader;
import javax.tools.DiagnosticCollector;
import javax.tools.JavaCompiler;
import javax.tools.JavaFileObject;
import javax.tools.StandardJavaFileManager;

public class FallbackCheck {
    public static void main(String[] args) throws Exception {
        Path root = Path.of(args[0]);
        String processors = args[1];
        Path src = root.resolve("src/p");
        Files.createDirectories(src);
        Path odd = src.resolve("Odd.java");
        Files.writeString(odd, "package p;\n\nimport org.merapi.testproc.Edit;\n\n@Edit\npublic class Odd {\n"
                + "    private final int v = 5;\n\n    @Edit\n    void unprintable() {\n"
                + "        System.out.println(v);\n    }\n}\n");
        JavaCompiler compiler = null;
        for (JavaCompiler c : ServiceLoader.load(JavaCompiler.class)) {
            if (c.name().equals("merapi")) {
                compiler = c;
            }
        }
        Path runOut = root.resolve("out-run");
        Files.createDirectories(runOut);
        ByteArrayOutputStream err = new ByteArrayOutputStream();
        int code = compiler.run(null, null, err, "-processorpath", processors, "-cp", processors, "-d",
                runOut.toString(), odd.toString());
        System.out.println("run " + code + " " + Files.isRegularFile(runOut.resolve("p/Odd.class")));
        System.out.println(err.toString(StandardCharsets.UTF_8).strip());
        Path taskOut = root.resolve("out-task");
        Files.createDirectories(taskOut);
        DiagnosticCollector<JavaFileObject> diagnostics = new DiagnosticCollector<>();
        try (StandardJavaFileManager fm = compiler.getStandardFileManager(null, null, StandardCharsets.UTF_8)) {
            boolean ok = compiler.getTask(null, fm, diagnostics,
                    List.of("-processorpath", processors, "-cp", processors, "-nowarn", "-Werror", "-d",
                            taskOut.toString()),
                    null, fm.getJavaFileObjects(odd)).call();
            System.out.println("task " + ok + " " + Files.isRegularFile(taskOut.resolve("p/Odd.class")));
        }
        diagnostics.getDiagnostics().forEach(d -> System.out.println("diagnostic " + d.getKind() + " "
                + d.getCode() + " " + d.getMessage(null)));
    }
}
