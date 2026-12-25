enum BE { A, B, C }
class B { static int k; static Integer I = 1; static boolean g() { return false; } static void m(BE e, BE f) { Integer z = (Integer) (switch (e) { case A -> 1; case C -> (Integer) (switch (f) { case B -> 2; default -> 3; }); default -> 4; }); } static void n(BE e) { switch (e) { case B: k++; break; case C: k--; case A: } } }
