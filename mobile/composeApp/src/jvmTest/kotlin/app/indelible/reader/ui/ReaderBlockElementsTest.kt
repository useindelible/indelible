package app.indelible.reader.ui

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonPrimitive
import java.io.File
import kotlin.test.Test
import kotlin.test.assertContains
import kotlin.test.assertEquals

class ReaderBlockElementsTest {
    @Test
    fun blockElementsMatchTheListTheWebReaderAndExtensionShare() {
        val shared =
            Json
                .parseToJsonElement(sharedBlockElementsFile().readText())
                .jsonArray
                .map { it.jsonPrimitive.content }

        assertEquals(shared, READER_BLOCK_ELEMENTS)
    }

    @Test
    fun highlightWrappingSkipsWhitespaceBetweenBlocks() {
        assertContains(READER_BRIDGE_JS, "var BLOCK_ELEMENTS = {\"address\": true,")
        assertContains(READER_BRIDGE_JS, "if (isCollapsedWhitespace(node)) continue;")
    }

    // Gradle runs JVM tests from the module directory; walking up finds the repository
    // root however deep the module sits.
    private fun sharedBlockElementsFile(): File =
        generateSequence(File("").absoluteFile) { it.parentFile }
            .map { File(it, "shared/block-elements.json") }
            .first { it.isFile }
}
