enum JE { A, B, C }
class J { static int k; static Integer I = 1; static boolean g() { return false; } static void m(JE e, JE f) { for (int i = switch (e) { case C -> 1; default -> 2; }; i < 5; i += switch (e) { case A -> 1; default -> 2; }) { switch (f) { case B: k++; } } } static void n(JE e) { switch (e) { case B: k++; break; case C: k--; case A: } } }
