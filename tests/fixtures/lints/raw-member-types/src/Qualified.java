class Tree<T> {
    class Leaf {
        class Vein {}
    }

    static class Forest {}

    void add(Wild.Leaf leaf) {}
}

@SuppressWarnings("rawtypes")
class Wild extends Tree {
    class Seed extends Leaf {}
}

class Wilder extends Wild {
    Leaf simple;
    Wilder.Leaf.Vein nested;
}

class Oak extends Tree<String> {
    Oak.Leaf leaf;
    Leaf.Vein vein;
}

class Grove<X> extends Tree<X> {
    Wild.Leaf wild;
    Wilder.Leaf[] wilder;
    Oak.Leaf oak;
    Grove.Leaf raw;
    Leaf mine;
    Wild.Forest forest;
    Class<?> literal = Wild.Leaf.class;

    class Branch {
        Object leaf(Object o) {
            return (Wild.Leaf) o;
        }
    }
}
