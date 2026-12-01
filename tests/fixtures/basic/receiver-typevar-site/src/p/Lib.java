package p;

import java.util.List;

class Hidden {
    public String f = "f";

    public String m() {
        return "m";
    }

    protected String prot() {
        return "prot";
    }
}

public class Lib {
    public static class A extends Hidden implements Runnable {
        public void run() {
        }
    }

    public static List<? extends A> as() {
        return List.of(new A());
    }

    public static <T extends A> T pick(T t) {
        return t;
    }

    public static Box<? extends A> box() {
        return new Box<>(new A());
    }

    public static class Box<T extends Hidden> {
        public final T value;

        public Box(T value) {
            this.value = value;
        }
    }
}
