import java.io.Serializable;

class DeserStats {
    interface F extends Serializable {
        int len(String s);
    }

    F method = String::length;
    F lambda = s -> s.length();
}
