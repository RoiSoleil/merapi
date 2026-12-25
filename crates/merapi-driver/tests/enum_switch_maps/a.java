enum AE { A, B, C }
class A { static int k; static Integer I = 1; static boolean g() { return false; } static void m(AE e, AE f) { switch (e) { case A: k = switch (f) { case C -> 1; case B -> 2; default -> 3; }; default: } } static void n(AE e) { switch (e) { case B: k++; break; case C: k--; case A: } } }
