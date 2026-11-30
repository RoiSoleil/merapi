import java.io.IOException;

public class E {
    interface A {
        void run() throws IOException;
    }

    interface B {
        void run() throws Exception;
    }

    interface C {
        void run();
    }

    static <T extends A & B> void both(T t) {
        t.run();
    }

    static <T extends A & C> void none(T t) {
        t.run();
    }
}
