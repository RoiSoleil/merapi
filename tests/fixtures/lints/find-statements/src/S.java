import java.io.*;
import java.util.*;
class S {
    List<String> f = new ArrayList<String>();
    void m(List<String> ls) throws Exception {
        for (Iterator<String> it = ls.iterator(); it.hasNext();) { }
        for (int i = 0, j = 1; i < j; i++) { }
        try (StringReader r = new StringReader("")) { }
        try (Reader r2 = new StringReader("")) { }
        for (String s : ls) {
            String t = s;
        }
        switch (ls.size()) {
            case 0 -> { String u = ""; }
            default -> { }
        }
        synchronized (this) {
            List<String> v = new ArrayList<String>();
        }
        label: {
            String w = "";
        }
    }
}
