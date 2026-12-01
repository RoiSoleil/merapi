package org.merapi.testproc;

import com.sun.source.util.JavacTask;
import com.sun.source.util.Plugin;
import com.sun.source.util.TaskEvent;
import com.sun.source.util.TaskListener;

public final class ThrowPlugin implements Plugin {
    @Override
    public String getName() {
        return "Throw";
    }

    @Override
    public void init(JavacTask task, String... args) {
        if (args.length > 0 && args[0].equals("init")) {
            throw new LinkageError("init failed");
        }
        task.addTaskListener(new TaskListener() {
            @Override
            public void finished(TaskEvent e) {
                if (e.getKind() == TaskEvent.Kind.ANALYZE) {
                    throw new IllegalStateException("listener failed");
                }
            }
        });
    }
}
