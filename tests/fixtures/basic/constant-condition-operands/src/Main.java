class Main { public static void main(String[] args) { System.out.println("ok"); } static final boolean D = true; static final int N = 4; int f; static int cnt() { return 1; }
  static class R { int v; }
  void m(int x, String s, Integer w) {
    int a = D ? 1 : x; long b = D ? 'c' : 2L * x; String c = D ? "k" : s; String d = D ? null : s; Integer e = D ? 5 : w; Object o = !D ? w : "z";
    int g = 2 + (D ? 3 : x); f = D ? N : x; switch (D ? 2 : x) { case 2: x++; } if ((D ? 1 : x) == 1) x--; while ((D ? 0 : x) > 1) x++;
    c += D ? 1 : x; c += (D ? "p" : s) + (D ? 2.5f : x) + (byte) (D ? 300 : x); System.out.println((D ? 'x' : 'y') + (D ? "" : s) + "q" + (D ? 7 : x));
    int h = D ? cnt() : 3; int i = D ? 9 : new Object() { int q() { return 2; } }.q(); char j = D ? 'a' : (char) x; boolean k = D ? true : x > 2; int l = -(D ? 1 : x); double n = (D ? 1 : x) / 2.0;
    assert (D ? 1 : x) == 1 : D ? "m" : s; int[] y = new int[D ? 3 : x]; y[D ? 1 : x] = D ? 2 : x; short z = (short) (D ? 1 : x); synchronized (D ? "lk" : s) { x += D ? 1 : x; } s.charAt(D ? 0 : x); }
  int r(int x) { return D ? 1 : x; }
}
