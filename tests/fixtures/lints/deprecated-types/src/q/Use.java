package q;

import java.util.ArrayList;
import java.util.List;
import java.util.Observable;
import p.Doc;
import p.Old;

class Use extends Old implements java.io.Serializable {
    Old field;
    Old.Nested nested;
    p.Old qualified;
    List<Old> list = new ArrayList<Old>();
    Old[] array;
    Observable observable;

    Old method(Old param) throws Exception {
        Old local = new Old();
        Object o = (Old) local;
        boolean b = o instanceof Old;
        Old.Doomed doomed = null;
        Doc doc = new Doc();
        doc.field = 1;
        doc.method();
        doc.notDeprecated();
        doc.both();
        Old.touch();
        Old.count++;
        p.Old.touch();
        Class<?> k = Old.Nested.class;
        int n = p.Old.count;
        return param;
    }

    @Deprecated
    void insideDeprecated() {
        Old quiet = null;
        Old.Doomed loud = null;
    }

    @SuppressWarnings("deprecation")
    void suppressed() {
        Old quiet = null;
    }
}
