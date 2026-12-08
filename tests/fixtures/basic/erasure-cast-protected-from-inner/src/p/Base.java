package p;

import java.util.ArrayList;
import java.util.List;

public class Base {
    protected static class Node {
        public String name() {
            return "node";
        }
    }

    protected List<Node> nodes() {
        List<Node> l = new ArrayList<>();
        l.add(new Node());
        return l;
    }
}
