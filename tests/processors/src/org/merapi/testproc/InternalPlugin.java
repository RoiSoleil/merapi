package org.merapi.testproc;

import com.sun.source.util.JavacTask;
import com.sun.source.util.Plugin;
import com.sun.source.util.TaskEvent;
import com.sun.source.util.TaskListener;
import com.sun.source.util.Trees;
import com.sun.tools.javac.comp.CompileStates;
import javax.tools.Diagnostic;

public final class InternalPlugin implements Plugin {
    @Override
    public String getName() {
        return "Internal";
    }

    @Override
    public void init(JavacTask task, String... args) {
        CompileStates.CompileState state = CompileStates.CompileState.FLOW;
        Trees trees = Trees.instance(task);
        task.addTaskListener(new TaskListener() {
            @Override
            public void finished(TaskEvent e) {
                if (e.getKind() == TaskEvent.Kind.ANALYZE) {
                    trees.printMessage(Diagnostic.Kind.NOTE, "internal " + state, e.getCompilationUnit(),
                            e.getCompilationUnit());
                }
            }
        });
    }
}
