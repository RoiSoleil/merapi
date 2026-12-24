class Main {
    sealed static void a() {}
    non-sealed static void b() {}
    sealed final int c = 1;
    non-sealed public Main(int i) {}
    sealed static int d;
    sealed final enum E { X }
    non-sealed class Z {}
    sealed static @interface An {}
}
