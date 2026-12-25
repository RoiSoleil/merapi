enum LE { A, B, C }
class L { static int k; static Integer I = 1; static boolean g() { return false; } static void m(LE e, LE f) { assert switch (e) { case C -> true; default -> false; } : switch (e) { case B -> 1; default -> 2; }; switch (f) { case A: k++; } } static void n(LE e) { switch (e) { case B: k++; break; case C: k--; case A: } } }
