class A {
    record B(int a) { B(int a) throws RuntimeException { this.a = a; } }
    record D(int... a) { D(int[] a) { this.a = a; } }
    record E(int[] a) { E(int... a) { this.a = a; } }
    record I(int... a) { I(int... a) { this.a = a; } }
    record J(int[] a) { J(int a[]) { this.a = a; } }
    record K(int a) { K(int a, int b) throws Exception { this(a); } }
}
