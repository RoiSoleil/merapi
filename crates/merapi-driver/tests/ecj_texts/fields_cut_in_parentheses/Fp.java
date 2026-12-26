class Fp {
  interface F { void m(String a, String b); }
  F block = (a, var b) -> { };
  F value = (a, String c) -> null;
  int sum = 1 + (a, var d);
  int call = unknown(a, int e);
  int wrong = "";
}
