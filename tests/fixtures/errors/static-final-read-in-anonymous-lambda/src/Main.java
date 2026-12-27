class Main {
    static final int X;

    static final int Z;

    static Object a = new Object() { Runnable r = () -> System.out.println(X); };

    static Object b = new Object() { Object c = new Object() { int y = X; }; };

    static Runnable d = () -> { new Object() { Runnable r = () -> System.out.println(Z); }; };

    static Object e = new Object() { void m() { System.out.println(X); } };

    static { X = 1; Z = 1; }

    static Object f = new Object() { Runnable r = () -> System.out.println(X); };

    final int y;

    Object g = new Object() { int z = Main.this.y; Runnable r = () -> System.out.println((Main.this).y); };

    Runnable h = () -> System.out.println((Main.this).y);

    Object i = new Object() { Runnable r = () -> System.out.println(y); };

    Main() { y = 1; }
}
