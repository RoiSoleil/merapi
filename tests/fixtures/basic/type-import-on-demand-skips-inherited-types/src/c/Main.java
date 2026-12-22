package c;

import static b.Kinds.*;

import a.Node.*;

class Main {
    public static void main(String[] args) {
        Kind kind = Kind.KIND;
        System.out.println(kind + " " + (new Leaf() != null));
    }
}
