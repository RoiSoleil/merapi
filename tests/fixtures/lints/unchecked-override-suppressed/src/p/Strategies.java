package p;

@SuppressWarnings({"rawtypes", "unchecked"})
public enum Strategies implements Strategy {
    PLAIN {
    },
    OVERRIDING {
        @Override
        public Object newInstanceOrNull(Class type) {
            return null;
        }
    };

    @Override
    public Object newInstanceOrNull(Class type) {
        return null;
    }
}
