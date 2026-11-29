class Z extends C {
    void m() {
        C c = new Z();
    }
}

class C extends D {
}

class D extends C {
}

class Base {
    static class Leaf {
    }
}

class Tree extends Base {
    static class Node extends Leaf {
    }
}

class Leaf extends Tree.Node {
}

class Outer<T> {
    class Inner extends Outer<T> {
    }
}
