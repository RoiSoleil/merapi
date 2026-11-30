import java.io.IOException;
import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

public class Main {
    interface B {
        void run() throws Exception;
    }

    interface A<X extends Exception> {
        void run() throws X;
    }

    static class Both implements B, A<IOException> {
        @Override
        public void run() {
            System.out.println("run");
        }
    }

    static <T extends B & A<IOException>> void both(T t) throws IOException {
        t.run();
    }

    static final int K = 1;

    @Target(ElementType.TYPE_PARAMETER)
    @interface Tp {
        int value();
    }

    static class Gen<@Tp(K) T> {
    }

    public static void main(String[] args) throws IOException {
        both(new Both());
        System.out.println(new Gen<String>() != null);
    }
}
