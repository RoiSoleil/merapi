import java.util.function.IntSupplier;

public class Main {
    int a = b;
    int b = 1;
    int c = this.d;
    int d = 2;
    static int e = e + 1;
    static int f = Main.g;
    static int g = 3;
    int h = g;
    static int i;
    IntSupplier j = () -> k;
    int k = 4;
    int m;

    {
        n = 5;
        m = n;
        p = (q) + 1;
    }

    int n;
    static int p;
    static int q;

    static {
        r = s;
    }

    static int r;
    static int s;

    void method() {
        int t = later;
    }

    int later;
}

enum Color {
    RED(GREEN),
    GREEN(null),
    BLUE {
        Color self = BLUE;
        int count = COUNT;
        int constant = LIMIT;
    };

    static int COUNT = 0;
    static final int LIMIT = 10;
    int x = COUNT;

    Color() {
        COUNT++;
        System.out.println(LIMIT + Color.COUNT);
    }

    Color(Color c) {
    }

    {
        int y = COUNT;
    }

    static {
        COUNT = 1;
    }

    void m() {
        COUNT++;
    }
}
