import java.io.Serializable;
import java.util.ArrayList;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;

public class IntersectionBoundOverrideReturn {
    interface Settable<V> {
        boolean doSet(V value);
    }

    abstract static class AbsF<V> implements Future<V> {
        public V get(long timeout, TimeUnit unit)
                throws InterruptedException, ExecutionException, TimeoutException {
            return null;
        }

        public V get() throws InterruptedException, ExecutionException {
            return null;
        }

        public boolean cancel(boolean mayInterruptIfRunning) {
            return false;
        }

        public boolean isCancelled() {
            return false;
        }

        public boolean isDone() {
            return false;
        }
    }

    static class ByMethod {
        public <T extends ArrayList<String> & Serializable> void m() {}

        public <T extends ArrayList<String> & Serializable, T1 extends T> void m2() {}

        public <FutureT extends AbsF<Integer> & Settable<Integer>> void m3() {}

        public <T extends ArrayList<String>> void m4() {}
    }

    static class ByClass<T extends ArrayList<String> & Serializable> {}

    static class ByClassFuture<FutureT extends AbsF<Integer> & Settable<Integer>> {}
}
