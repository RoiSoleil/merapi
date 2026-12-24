class Main { public static void main(String[] args) { System.out.println("ok"); } void test() { Object o = new Object(); int k = 3;
  class L1 { Object t() { return o; } int z() { return k; } }
  class L2 { void u() { Runnable r = () -> { System.out.println(o); System.out.println(k); }; } }
  class L3 { void u() { Runnable r = () -> { System.out.println(k); new L1(); }; } }
  } }
