import java.io.IOException;
import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

public class Main {
    interface I {
        int x = 1;
    }

    interface J {
        int x = 2;
    }

    int x = 3;

    class In implements I, J {
        int g() {
            return x;
        }

        class Deeper {
            int h() {
                return x;
            }
        }
    }

    interface B {
        void run() throws Exception;
    }

    interface A<X extends Exception> {
        void run() throws X;
    }

    static <T extends B & A<IOException>> void both(T t) {
        t.run();
    }

    @Target(ElementType.TYPE_PARAMETER)
    @interface Tp {
        int value();
    }

    static class Gen<@Tp(K) T> {
        static final int K = 1;
    }
}
