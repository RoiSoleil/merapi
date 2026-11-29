package org.merapi.testproc;

import com.sun.source.tree.CompilationUnitTree;
import com.sun.source.tree.MethodTree;
import com.sun.source.util.JavacTask;
import com.sun.source.util.Plugin;
import com.sun.source.util.TaskEvent;
import com.sun.source.util.TaskListener;
import com.sun.source.util.TreePathScanner;
import com.sun.source.util.Trees;
import javax.tools.Diagnostic;

public class CountPlugin implements Plugin {
    @Override
    public String getName() {
        return "Count";
    }

    Diagnostic.Kind kind() {
        return Diagnostic.Kind.WARNING;
    }

    @Override
    public void init(JavacTask task, String... args) {
        Trees trees = Trees.instance(task);
        Diagnostic.Kind kind = kind();
        task.addTaskListener(new TaskListener() {
            @Override
            public void finished(TaskEvent e) {
                if (e.getKind() != TaskEvent.Kind.ANALYZE) {
                    return;
                }
                CompilationUnitTree cu = e.getCompilationUnit();
                new TreePathScanner<Void, Void>() {
                    @Override
                    public Void visitMethod(MethodTree method, Void unused) {
                        if (method.getName().toString().startsWith("bad")) {
                            trees.printMessage(kind, "method " + method.getName() + " is "
                                    + String.join(" ", args) + "bad", method, cu);
                        }
                        return super.visitMethod(method, unused);
                    }
                }.scan(cu, null);
            }
        });
    }
}
