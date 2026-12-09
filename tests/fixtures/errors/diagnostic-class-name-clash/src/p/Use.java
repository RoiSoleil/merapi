package p;

import java.util.ArrayList;

class List {}

class Use {
    class Inner {}

    void m(java.util.List<String> l, ArrayList<Integer> a) {
        List x = l;
        Inner i = new q.Inner();
        String s = a;
        q.Inner.Use u = this;
        Use v = new q.Inner.Use();
        missing(new q.Inner.Use());
        java.util.List<List> w = new ArrayList<java.util.List<String>>();
    }
}
