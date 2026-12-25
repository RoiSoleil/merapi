enum DE { A, B, C }
class D { static int k; static Integer I = 1; static boolean g() { return false; } static void m(DE e, DE f) { k *= switch (e) { case B -> 1; default -> 2; }; Runnable r = () -> { switch (f) { case C: k++; } }; switch (e) { case A: k++; } } static void n(DE e) { switch (e) { case B: k++; break; case C: k--; case A: } } }
