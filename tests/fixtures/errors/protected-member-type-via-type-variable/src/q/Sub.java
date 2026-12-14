package q;

public class Sub<T extends p.Base> extends p.Base {
    T.Prot x;
}

class ValidCross<T extends p.Base, U extends T> extends p.Base {
    U.Prot x;
    U.Open y;
}
