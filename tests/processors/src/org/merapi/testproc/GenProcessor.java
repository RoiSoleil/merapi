package org.merapi.testproc;

import java.io.IOException;
import java.io.Writer;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import javax.annotation.processing.AbstractProcessor;
import javax.annotation.processing.RoundEnvironment;
import javax.annotation.processing.SupportedAnnotationTypes;
import javax.annotation.processing.SupportedOptions;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.Element;
import javax.lang.model.element.PackageElement;
import javax.lang.model.element.TypeElement;
import javax.tools.Diagnostic;
import javax.tools.FileObject;
import javax.tools.StandardLocation;

@SupportedAnnotationTypes("org.merapi.testproc.Gen")
@SupportedOptions({"gen.note", "gen.error", "gen.warn", "gen.throw", "gen.thread"})
public final class GenProcessor extends AbstractProcessor {
    private final List<String> generated = new ArrayList<>();
    private int round;

    @Override
    public SourceVersion getSupportedSourceVersion() {
        return SourceVersion.latestSupported();
    }

    @Override
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment env) {
        round++;
        String note = processingEnv.getOptions().get("gen.note");
        if (note != null && round == 1) {
            processingEnv.getMessager().printMessage(Diagnostic.Kind.NOTE, note);
        }
        if (processingEnv.getOptions().containsKey("gen.thread") && round == 1) {
            processingEnv.getMessager().printMessage(Diagnostic.Kind.NOTE,
                    "thread " + Thread.currentThread().getName());
        }
        if (processingEnv.getOptions().containsKey("gen.throw")) {
            throw new IllegalStateException("gen.throw requested");
        }
        if (env.processingOver()) {
            try {
                FileObject list = processingEnv.getFiler()
                        .createResource(StandardLocation.CLASS_OUTPUT, "", "META-INF/gen.txt");
                try (Writer w = list.openWriter()) {
                    for (String name : generated) {
                        w.write(name);
                        w.write('\n');
                    }
                }
            } catch (IOException e) {
                processingEnv.getMessager().printMessage(Diagnostic.Kind.ERROR, e.toString());
            }
            return false;
        }
        for (Element element : env.getElementsAnnotatedWith(Gen.class)) {
            TypeElement type = (TypeElement) element;
            String simple = type.getSimpleName().toString();
            if (simple.equals(processingEnv.getOptions().get("gen.error"))) {
                processingEnv.getMessager().printMessage(Diagnostic.Kind.ERROR, "rejected " + simple, element);
                continue;
            }
            if (simple.equals(processingEnv.getOptions().get("gen.warn"))) {
                processingEnv.getMessager().printMessage(Diagnostic.Kind.WARNING, "warned " + simple, element);
            }
            PackageElement pkg = processingEnv.getElementUtils().getPackageOf(type);
            String packageName = pkg.isUnnamed() ? "" : pkg.getQualifiedName().toString();
            String name = simple + "Gen";
            String qualified = packageName.isEmpty() ? name : packageName + "." + name;
            try (Writer w = processingEnv.getFiler().createSourceFile(qualified, type).openWriter()) {
                if (!packageName.isEmpty()) {
                    w.write("package " + packageName + ";\n");
                }
                w.write("public final class " + name + " {\n");
                w.write("    public static String hello() { return \"" + simple + " round " + round + "\"; }\n");
                w.write("}\n");
            } catch (IOException e) {
                processingEnv.getMessager().printMessage(Diagnostic.Kind.ERROR, e.toString(), element);
            }
            generated.add(qualified);
        }
        return true;
    }
}
