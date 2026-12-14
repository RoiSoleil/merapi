class Field<T extends p.Base> {
    T.Prot x;
    T.ProtNS y;
}

class Return<T extends p.Base> {
    T.Prot m() {
        return null;
    }
}

class Param<T extends p.Base> {
    void m(T.Prot x) {}
}

class Throws<T extends p.Base> {
    void m() throws T.Prot {}
}

class GenericArg<T extends p.Base> {
    java.util.List<T.Prot> l;
}

class Private<T extends p.Base> {
    T.Priv x;
}

class Pkg<T extends p.Base> {
    T.PkgInner x;
}

class Cross<T extends p.Base, U extends T> {
    U.Prot x;
}

class CrossBound<T extends p.Base, U extends T.Prot> {}

class MethodBound {
    static class Inner<T extends p.Base> {
        <U extends T.Prot> void m() {}
    }
}

class NestedBound<T extends p.Base> {
    class Inner<U extends T.Prot> {}
}

record Rec<T extends p.Base>(T.Prot x) {}

class ValidPublic<T extends p.Base> {
    T.Open x;
}
