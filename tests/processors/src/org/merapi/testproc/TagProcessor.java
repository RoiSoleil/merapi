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
@SupportedOptions({"tag.init", "tag.old"})
public final class TagProcessor extends AbstractProcessor {
    @Override
    public synchronized void init(ProcessingEnvironment env) {
        super.init(env);
        if (env.getOptions().containsKey("tag.init")) {
            env.getMessager().printMessage(Diagnostic.Kind.NOTE, "tag init");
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
