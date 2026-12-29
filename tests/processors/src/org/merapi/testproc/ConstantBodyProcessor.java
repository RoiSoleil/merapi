package org.merapi.testproc;

import java.io.IOException;
import java.io.UncheckedIOException;
import java.io.Writer;
import java.util.LinkedHashSet;
import java.util.Set;
import javax.annotation.processing.AbstractProcessor;
import javax.annotation.processing.RoundEnvironment;
import javax.annotation.processing.SupportedAnnotationTypes;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.Element;
import javax.lang.model.element.TypeElement;
import javax.lang.model.element.VariableElement;
import javax.lang.model.util.ElementFilter;
import javax.tools.Diagnostic;

@SupportedAnnotationTypes("*")
public class ConstantBodyProcessor extends AbstractProcessor {
    private final Set<TypeElement> roots = new LinkedHashSet<>();
    private boolean generated;

    @Override
    public SourceVersion getSupportedSourceVersion() {
        return SourceVersion.latest();
    }

    @Override
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment round) {
        roots.addAll(ElementFilter.typesIn(round.getRootElements()));
        roots.forEach(this::visit);
        if (!generated) {
            generated = true;
            try (Writer out = processingEnv.getFiler().createSourceFile("p.Generated").openWriter()) {
                out.write("package p; enum Generated { A(1) { }; private Generated(int i) { } }");
            } catch (IOException e) {
                throw new UncheckedIOException(e);
            }
        }
        return false;
    }

    private void visit(TypeElement type) {
        for (VariableElement field : ElementFilter.fieldsIn(type.getEnclosedElements())) {
            if (field.getKind() == javax.lang.model.element.ElementKind.ENUM_CONSTANT) {
                Element body = body(field);
                processingEnv.getMessager().printMessage(Diagnostic.Kind.NOTE, field + " " + (body != null));
            }
        }
        ElementFilter.typesIn(type.getEnclosedElements()).forEach(this::visit);
    }

    private Element body(VariableElement field) {
        try {
            return (Element) javax.lang.model.util.Elements.class
                    .getMethod("getEnumConstantBody", VariableElement.class)
                    .invoke(processingEnv.getElementUtils(), field);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }
}
