import q.*;

class Extends extends Y1 {
}

class ExtendsQualified extends q.Y2 {
    void m() {
        toString();
    }
}

abstract class Implements implements Runnable, I1 {
}

interface Extended extends I2 {
}

class TwoMissing extends B1<String> implements I3 {
}

class QualifiedGeneric extends q.B2<String> {
}

class Same extends Y1 {
}

class OfExtends extends Extends {
}

enum Constants implements I4 {
    X;

    public void y() {
    }
}

record Data(int x) implements I5 {
    public void y() {
    }
}

class Nested extends O1.In {
}

class Outer {
    class Member extends Y3 {
    }

    void m() {
        class Local extends Y4 {
        }
    }
}

class Bound<T extends Y5> {
    <U extends Runnable & I9> void m(U u) {
    }
}
