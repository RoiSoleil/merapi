abstract class Twin<K> {
    private Twin<K> inverse;
    private int count;
    static class Inverse<K> extends Twin<K> {
        Object other() { super.count++; return super.inverse.toString(); }
    }
}
