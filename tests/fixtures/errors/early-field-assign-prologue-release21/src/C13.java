class C13 extends B {
    int y = 3;
    int z;

    C13(int s) { super(y = s); }

    C13() { z = 1; super(0); }

    C13(long s) { this.y = 1; super(0); }
}
