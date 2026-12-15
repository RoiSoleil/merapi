package p;

import java.io.Serializable;
import java.util.ArrayList;
import java.util.List;

public class A implements Serializable {
    String block = """
        trailing   
        """;

    /** @deprecated old */
    public void old() {
    }

    @Deprecated
    public void older() {
    }

    @SuppressWarnings("unused")
    public List raw() {
        List<String> list = (List<String>) new ArrayList();
        String s = """
            text \
            """;
        int x = 1 / 0;
        switch (x) {
            case 1:
                old();
            case 2:
                break;
        }
        return list;
    }
}
