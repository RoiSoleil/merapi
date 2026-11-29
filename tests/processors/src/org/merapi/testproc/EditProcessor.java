package org.merapi.testproc;

import com.sun.source.util.Trees;
import com.sun.tools.javac.code.Flags;
import com.sun.tools.javac.processing.JavacProcessingEnvironment;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.TreeMaker;
import com.sun.tools.javac.util.Context;
import com.sun.tools.javac.util.List;
import com.sun.tools.javac.util.Names;
import java.io.IOException;
import java.io.Writer;
import java.util.Set;
import javax.annotation.processing.AbstractProcessor;
import javax.annotation.processing.RoundEnvironment;
import javax.annotation.processing.SupportedAnnotationTypes;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.Element;
import javax.lang.model.element.ElementKind;
import javax.lang.model.element.TypeElement;

@SupportedAnnotationTypes("org.merapi.testproc.Edit")
public final class EditProcessor extends AbstractProcessor {
    private final Set<String> done = new java.util.HashSet<>();

    @Override
    public SourceVersion getSupportedSourceVersion() {
        return SourceVersion.latestSupported();
    }

    @Override
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment env) {
        if (env.processingOver()) {
            return false;
        }
        Context context = ((JavacProcessingEnvironment) processingEnv).getContext();
        TreeMaker make = TreeMaker.instance(context);
        Names names = Names.instance(context);
        Trees trees = Trees.instance(processingEnv);
        for (Element element : env.getElementsAnnotatedWith(Edit.class)) {
            if (!done.add(element.getEnclosingElement() + "." + element)) {
                continue;
            }
            if (element.getKind() == ElementKind.METHOD) {
                JCTree.JCMethodDecl method = (JCTree.JCMethodDecl) trees.getTree(element);
                if (method.body == null) {
                    continue;
                }
                make.at(method.pos);
                JCTree.JCExpression println = make.Select(
                        make.Select(make.Ident(names.fromString("System")), names.fromString("out")),
                        names.fromString("println"));
                JCTree.JCStatement trace = make.Exec(make.Apply(List.nil(), println,
                        List.of(make.Literal("enter " + method.name))));
                method.body.stats = method.body.stats.prepend(trace);
                if (method.name.toString().equals("unprintable")) {
                    JCTree.JCStatement odd = make.VarDef(make.Modifiers(0), names.fromString("not valid"),
                            make.TypeIdent(com.sun.tools.javac.code.TypeTag.INT), make.Literal(0));
                    method.body.stats = method.body.stats.prepend(odd);
                }
                continue;
            }
            JCTree.JCClassDecl type = (JCTree.JCClassDecl) trees.getTree(element);
            make.at(type.pos);
            List<JCTree> getters = List.nil();
            for (JCTree def : type.defs) {
                if (def instanceof JCTree.JCVariableDecl field && (field.mods.flags & Flags.STATIC) == 0) {
                    String name = field.name.toString();
                    String getter = "get" + Character.toUpperCase(name.charAt(0)) + name.substring(1);
                    getters = getters.append(make.MethodDef(make.Modifiers(Flags.PUBLIC),
                            names.fromString(getter), (JCTree.JCExpression) field.vartype.clone(), List.nil(),
                            List.nil(), List.nil(),
                            make.Block(0, List.of(make.Return(make.Ident(field.name)))), null));
                }
            }
            JCTree.JCVariableDecl marker = make.VarDef(make.Modifiers(Flags.PUBLIC | Flags.STATIC | Flags.FINAL),
                    names.fromString("EDITED"), make.Ident(names.fromString("String")),
                    make.Literal(type.name.toString()));
            for (JCTree def : type.defs) {
                if (def instanceof JCTree.JCVariableDecl field && field.init != null
                        && field.name.toString().startsWith("twice")) {
                    field.init = make.Binary(JCTree.Tag.MUL, field.init, make.Literal(2));
                }
            }
            type.defs = type.defs.prepend(marker).appendList(getters);
            type.mods.flags |= Flags.FINAL;
            String name = ((TypeElement) element).getQualifiedName() + "Edited";
            try (Writer w = processingEnv.getFiler().createSourceFile(name, element).openWriter()) {
                int dot = name.lastIndexOf('.');
                if (dot > 0) {
                    w.write("package " + name.substring(0, dot) + ";\n");
                }
                w.write("final class " + name.substring(dot + 1) + " {}\n");
            } catch (IOException e) {
                throw new IllegalStateException(e);
            }
        }
        return true;
    }
}
