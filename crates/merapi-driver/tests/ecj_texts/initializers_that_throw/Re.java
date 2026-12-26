class Re {
  int first;
  { throw new RuntimeException(); }
  int second = 1;
  static { while (true) { } }
  static int third = 2;
  static { int a = 1; }
}
