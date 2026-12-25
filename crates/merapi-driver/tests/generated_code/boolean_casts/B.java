package boolean_casts;
class B { static int c5(int k, boolean b) { if ((boolean) switch (k) { case 1 -> false; case 2 -> true; default -> b; }) return 1; return 2; } static int c6(int k, boolean b) { while (b && (boolean) (switch (k) { case 1 -> false; case 2 -> true; default -> b; })) k++; return 2; }
 static int d1(boolean a, boolean b) { if ((boolean) (a && b)) return 1; return 2; } static int d2(boolean a, boolean b) { if ((boolean) (a ? b : !b)) return 1; return 2; } static int d3(boolean a, int b) { if ((boolean) (b > 1) || a) return 1; return 2; } static int d4(boolean a, int b) { if (!(boolean) !a) return 1; return 2; }
 static int d5(int k, boolean b) { if (b && (switch (k) { case 1 -> false; case 2 -> true; default -> b; })) return 1; return 2; }
 static int d6(int k, boolean b) { if (b && (switch (k) { case 1: yield false; case 2: b = true; default: yield !b; })) return 1; return 2; } static int d7(int k, boolean b) { if ((boolean) (switch (k) { case 1: throw new RuntimeException(); default: yield b && k > 2; })) return 1; return 2; }
 void z() { class L { int q = 1; void w() { class M { int r = q; } new M(); } } new L().w(); }
}
