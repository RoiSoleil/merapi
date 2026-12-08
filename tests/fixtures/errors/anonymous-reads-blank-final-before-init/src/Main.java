public class Main {
    final int x;
    final int y;
    final Object early = new Object() {
        int a = x;
        int b;
        {
            b = y + 1;
        }
        int later() {
            return x;
        }
        Runnable r = () -> System.out.println(x);
    };

    {
        x = 12;
    }

    final Object after = new Object() {
        int c = x;
    };

    Main() {
        Object before = new Object() {
            int d = y;
        };
        y = 3;
        Object done = new Object() {
            int e = y;
        };
    }

    Main(String s) {
        y = 4;
    }

    Main(int v) {
        this();
        Object any = new Object() {
            int f = y;
        };
    }
}
