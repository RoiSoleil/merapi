package org.merapi.testproc;

import java.util.Set;
import javax.annotation.processing.AbstractProcessor;
import javax.annotation.processing.ProcessingEnvironment;
import javax.annotation.processing.RoundEnvironment;
import javax.annotation.processing.SupportedAnnotationTypes;
import javax.annotation.processing.SupportedOptions;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.Element;
import javax.lang.model.element.TypeElement;
import javax.tools.Diagnostic;

@SupportedAnnotationTypes({"org.merapi.testproc.Tag", "org.merapi.testproc.TypeTag"})
@SupportedOptions({"tag.init", "tag.old", "tag.banner", "tag.lookup", "tag.write"})
public final class TagProcessor extends AbstractProcessor {
    @Override
    public synchronized void init(ProcessingEnvironment env) {
        super.init(env);
        if (env.getOptions().containsKey("tag.init")) {
            env.getMessager().printMessage(Diagnostic.Kind.NOTE, "tag init");
        }
        if (env.getOptions().containsKey("tag.banner")) {
            System.err.println("tag banner");
        }
        String lookup = env.getOptions().get("tag.lookup");
        if (lookup != null) {
            env.getMessager().printMessage(Diagnostic.Kind.NOTE,
                    "tag lookup " + lookup + " " + (env.getElementUtils().getTypeElement(lookup) != null));
        }
        if (env.getOptions().containsKey("tag.write")) {
            try (java.io.Writer writer = env.getFiler()
                    .createResource(javax.tools.StandardLocation.CLASS_OUTPUT, "", "tag.txt").openWriter()) {
                writer.write("tag\n");
            } catch (java.io.IOException e) {
                throw new java.io.UncheckedIOException(e);
            }
        }
    }

    @Override
    public SourceVersion getSupportedSourceVersion() {
        return processingEnv.getOptions().containsKey("tag.old")
                ? SourceVersion.RELEASE_17
                : SourceVersion.latestSupported();
    }

    @Override
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment env) {
        for (TypeElement annotation : annotations) {
            for (Element element : env.getElementsAnnotatedWith(annotation)) {
                processingEnv.getMessager().printMessage(Diagnostic.Kind.NOTE,
                        "tag " + element.getKind() + " " + element);
            }
        }
        return true;
    }
}
