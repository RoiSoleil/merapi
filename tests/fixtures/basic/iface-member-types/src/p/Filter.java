package p;

public interface Filter {
    enum Result { ALLOW, BLOCK }

    class Default implements Filter {
        public Result check(Class<?> c) {
            return c == null ? Result.BLOCK : Result.ALLOW;
        }
    }

    interface Nested {
        record Pair(int a, int b) { }

        String NAME = "nested";
    }

    abstract class Base {
        public abstract int value();
    }

    Result check(Class<?> c);
}
