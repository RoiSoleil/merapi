import java.util.ArrayList;
import java.util.List;

class Source {
    List<String> names() {
        return new ArrayList<>();
    }
}

class RawSource extends Source {
    @Override
    @SuppressWarnings("rawtypes")
    List names() {
        return new ArrayList();
    }
}

interface Provider {
    List<Integer> values();
}

class RawProvider implements Provider {
    @SuppressWarnings("rawtypes")
    public List values() {
        return new ArrayList();
    }
}

class Quiet extends Source {
    @Override
    @SuppressWarnings({"rawtypes", "unchecked"})
    List names() {
        return new ArrayList();
    }
}
