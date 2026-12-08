public class Main<T> {
    class Inner {
        T t;
    }

    static class Nested {
        {
            Inner i = null;
        }
    }

    static void m() {
        Inner i = null;
    }

    class Ok {
        Inner i;
    }
}
