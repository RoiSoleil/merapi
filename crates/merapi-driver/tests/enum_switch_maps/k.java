enum KE { A, B, C }
class K { static int k; static Integer I = 1; static boolean g() { return false; } static void m(KE e, KE f) { I = (switch (e) { case C -> 1; case B -> 5; default -> 2; }); I += switch (f) { case A -> 1; default -> 2; }; } static void n(KE e) { switch (e) { case B: k++; break; case C: k--; case A: } } }
