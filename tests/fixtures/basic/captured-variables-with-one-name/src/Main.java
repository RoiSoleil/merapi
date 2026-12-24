class Main { public static void main(String[] args) { System.out.println("ok"); } void test() { Object o = new Object(); int k = 3;
  class L1 { Object t() { return o; } int z() { return k; } }
  class L2 { void u() { Object o = new Object(); class L3 extends L1 { Object v() { return o; } } new L3(); L1 a = new L1() { Object w() { return o; } }; } }
  } }
