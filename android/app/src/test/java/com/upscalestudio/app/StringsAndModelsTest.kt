package com.upscalestudio.app

import com.upscalestudio.app.data.AppLanguage
import com.upscalestudio.app.data.Strings
import com.upscalestudio.app.engine.ModelManager
import com.upscalestudio.app.engine.UpdateChecker
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class StringsAndModelsTest {
    @Test
    fun formatsPersianAndEnglishDigits() {
        assertEquals("۱۲۸۰×۷۲۰", Strings.fmtNum(AppLanguage.FA, "1280×720"))
        assertEquals("1280×720", Strings.fmtNum(AppLanguage.EN, "1280×720"))
    }

    @Test
    fun formatsSizesAndDurations() {
        assertEquals("2.0 MB", Strings.formatBytes(AppLanguage.EN, 2L * 1024L * 1024L))
        assertTrue(Strings.formatBytes(AppLanguage.FA, 512L * 1024L).contains("۵۱۲"))
        assertEquals("1:05", Strings.formatDuration(AppLanguage.EN, 65_000L))
        assertEquals("۱:۰۵", Strings.formatDuration(AppLanguage.FA, 65_000L))
    }

    @Test
    fun curatedModelsIncludeDefaultAndDownloadableSpecs() {
        val models = ModelManager.CURATED_MODELS
        assertTrue(models.any { it.id == ModelManager.DEFAULT_MODEL_ID && it.builtin })
        models.filter { !it.builtin }.forEach { m ->
            assertTrue("binUrl missing for ${m.id}", m.binUrl.startsWith("https://"))
            assertTrue("paramUrl missing for ${m.id}", m.paramUrl.startsWith("https://"))
        }
    }

    @Test
    fun comparesSemanticVersionsCorrectly() {
        assertTrue(UpdateChecker.isNewerVersion("1.4.0", "1.3.0"))
        assertTrue(UpdateChecker.isNewerVersion("v1.3.1", "1.3.0"))
        assertTrue(UpdateChecker.isNewerVersion("2.0.0", "1.9.9"))
        assertFalse(UpdateChecker.isNewerVersion("1.3.0", "1.3.0"))
        assertFalse(UpdateChecker.isNewerVersion("1.2.9", "1.3.0"))
    }
}
