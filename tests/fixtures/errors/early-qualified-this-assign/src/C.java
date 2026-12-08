class B { int inheritedX; B(int i){} }
class C extends B { int y = 3; int z;
 C(){ super(C.this.z = 1); }
 C(int a){ super((C.this).z = 1); }
 C(long a){ C.this.z = 1; super(0); }
 C(short a){ super(C.this.inheritedX = 1); }
 C(byte a){ super(C.this.y = 1); }
}
