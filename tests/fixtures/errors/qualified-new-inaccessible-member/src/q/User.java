package q;

import p.A;

class User {
    Object hidden = new A().new Hidden();
    Object pkg = new A().new Pkg();
    Object prot = new A().new Prot();
    Object anon = new A().new Hidden() {};
    Object open = new A().new Open();
}

class Sub extends A {
    Object prot = new A().new Prot();
    Object own = this.new Prot();
}
