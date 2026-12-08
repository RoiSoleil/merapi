public class X {
    int h(Integer o) { return switch (o) { case 1L -> 1; default -> 2; }; }
    int i(Integer o) { return switch (o) { case 'a' -> 1; default -> 2; }; }
    int j(Character o) { return switch (o) { case 1 -> 1; default -> 2; }; }
    int k(Byte o) { return switch (o) { case 1000 -> 1; default -> 2; }; }
    int l(Short o) { return switch (o) { case 'a' -> 1; default -> 2; }; }
    int m(int o) { return switch (o) { case 1L -> 1; default -> 2; }; }
    void n(Integer o) { switch (o) { case 1L: break; case 2: break; } }
}
